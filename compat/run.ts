import { $ } from 'bun'
import { appendFile } from 'node:fs/promises'
import os from 'node:os'
import { parseArgs } from 'node:util'

import {
  compatDir,
  fetchPayload,
  installOverlay,
  payloadDir,
  pinNewest,
} from './src/checkout.ts'
import { compareTranscripts } from './src/compare.ts'
import { checkRecorded, compareApps, findConfigs, startPortedApps } from './src/config.ts'
import { askBoth, compareRandomRequests, type Purpose, writeDatabaseAdapter } from './src/random.ts'
import { compareRandomWrites, writeToBoth } from './src/writes.ts'
import {
  matches,
  readAreas,
  readExclusions,
  readPassLists,
  readRandomRules,
  readReference,
  readUnreachable,
  suiteOf,
  writePassList,
  writeReference,
  writeSkipped,
  writeUnreachable,
} from './src/lists.ts'
import {
  findFiles,
  portedApps,
  type Results,
  runSuites,
  type Target,
  type TestResult,
  writeTimings,
} from './src/suites.ts'

const usage = `bun compat/run.ts <command>

  fetch                  download Payload at the pinned commit and install it
  services               start the databases and storage emulators the tests need, with Docker
  lock                   the same, and write payload.lock again after a change of payload.json
  update                 write the newest release of Payload 4 to payload.json
  reference [suite...]   run Payload's suites against real Payload and compare with compat/reference
  try [suite...]         run Payload's suites against Cargohold and show what fails
  compare [suite...]     run suites on both and compare every answer, row and table
  config [app...]        compare the finished config and GraphQL schema of every Payload test app
  mixed [suite...]       run suites on one database, Payload and Cargohold taking turns
  loopback [suite...]    run suites through the stand-in with real Payload behind it
  random [app...]        send the same random requests to both and compare the answers
  writes [app...]        the same with random creates, updates and deletes, each server with its own database
  pass                   run every test in compat/pass against Cargohold, all have to pass

A suite is a folder in Payload's test/, or one file in it, such as sort/int.spec.ts.

  --area NAME            only the suites of this area, for try, compare, mixed and pass
  --add                  try: add the tests that pass to the list of --area
  --record               reference: write what passed to compat/reference
                         loopback: write what failed to compat/unreachable
  --ported               config: compare what the ported apps define, not Payload's own input
  --saved                config: compare with what the last run got from Payload
  --jobs N               run N suites at the same time
  --retry N              repeat a failed test up to N times
  --seconds N            random, writes: how long to send requests to each app
  --seed N               random, writes: repeat the requests of an earlier run
  --ask REQUEST          random: send only this request, such as '/posts?limit=1', and show both answers
                         writes: send only this write, as the report shows it, such as 'create posts {"title":"a"}'
  --database NAME        postgres (default), sqlite or mongodb, pass runs the lists of all when it is missing

config, pass, random, try and writes need CARGOHOLD_TESTAPP, the path of the cargohold-testapp program.`

const { positionals, values: options } = parseArgs({
  allowPositionals: true,
  options: {
    add: { default: false, type: 'boolean' },
    area: { type: 'string' },
    ask: { multiple: true, type: 'string' },
    database: { type: 'string' },
    jobs: { default: String(Math.max(1, Math.min(4, os.availableParallelism()))), type: 'string' },
    ported: { default: false, type: 'boolean' },
    saved: { default: false, type: 'boolean' },
    record: { default: false, type: 'boolean' },
    retry: { type: 'string' },
    seconds: { default: '20', type: 'string' },
    seed: { default: String(Date.now() % 2 ** 31), type: 'string' },
  },
})

const [command, ...suites] = positionals
const { area, database = 'postgres' } = options
const jobs = Number(options.jobs)
const summary: string[] = []

const report = async (text: string) => {
  console.log(text)
  summary.push(text)
}

const finish = async (problems: string[]) => {
  if (problems.length) {
    await report(`\n${problems.length} problems:\n\n${problems.map((line) => `- ${line}`).join('\n')}`)
  }
  if (process.env.GITHUB_STEP_SUMMARY) {
    await appendFile(process.env.GITHUB_STEP_SUMMARY, summary.join('\n') + '\n')
  }
  process.exit(problems.length ? 1 : 0)
}

const untouched = 'it never calls Cargohold, so it says nothing about it'

const firstLine = (text = '') => text.split('\n')[0]!.slice(0, 300)

const count = (tests: Iterable<TestResult>, state: TestResult['state']) =>
  [...tests].filter((test) => test.state === state).length

const table = async (results: Results) => {
  const states = ['passed', 'failed', 'untouched', 'skipped', 'todo'] as const
  const row = (name: string, cells: Array<number | string>) => `| ${[name, ...cells].join(' | ')} |`
  const groups = Map.groupBy(results.tests.values(), (test) => suiteOf(test.id))
  await report([row('suite', [...states]), row('---', states.map(() => '---:'))].join('\n'))
  for (const suite of [...groups.keys()].sort()) {
    await report(row(suite, states.map((state) => count(groups.get(suite)!, state))))
  }
  await report(row('**all**', states.map((state) => count(results.tests.values(), state))))
}

const prepare = async () => {
  await fetchPayload()
  await installOverlay()
}

const selectFiles = async (chosen: string[]) => {
  const files = await findFiles()
  const known = new Set([...files, ...files.map(suiteOf)])
  const unknown = chosen.filter((name) => !known.has(name))
  if (unknown.length) {
    throw new Error(`Payload has no integration tests in ${unknown.join(', ')}`)
  }
  return chosen.length
    ? files.filter((file) => chosen.includes(suiteOf(file)) || chosen.includes(file))
    : files
}

const reference = async () => {
  await prepare()
  const { ignored, owners } = await readAreas()
  const found = await selectFiles(suites)
  const all = found.filter((file) => !ignored.has(suiteOf(file)))
  const exclusions = await readExclusions(database)
  const patterns = exclusions.flatMap(({ tests }) => tests)
  const excluded = (id: string) => patterns.some((pattern) => matches(pattern, id))
  const wholeFiles = new Set(patterns.filter((pattern) => pattern.endsWith('.spec.ts')))
  const files = all.filter((file) => !wholeFiles.has(file))

  const results = await runSuites({
    database,
    files,
    jobs,
    retry: Number(options.retry ?? 0),
    target: 'payload',
  })
  const ran = new Set(files)
  const fileOf = (id: string) => id.split(' > ')[0]!
  const passed = [...results.tests.values()].filter((test) => test.state === 'passed')
  const problems = [...results.fileErrors]
    .filter(([file]) => !excluded(file))
    .map(([file, error]) => `${file}: ${firstLine(error)}`)

  for (const suite of new Set(all.map(suiteOf))) {
    if (!owners.has(suite)) {
      problems.push(`${suite}: docs/compatibility.md gives this suite to no area`)
    }
  }

  for (const test of results.tests.values()) {
    if (test.state === 'failed' && !excluded(test.id)) {
      problems.push(`${test.id}: ${firstLine(test.error)}`)
    }
  }

  const expected = passed.map(({ id }) => id).filter((id) => !excluded(id))
  if (options.record) {
    for (const [suite, ids] of Map.groupBy(expected, suiteOf)) {
      await writeReference(database, suite, ids)
    }
    const skipped = [...results.tests.values()].filter(({ state }) => ['pending', 'skipped', 'todo'].includes(state))
    await writeSkipped(database, new Set(all.map(suiteOf)), skipped.map(({ id }) => id))
    await writeTimings(results.durations)
  } else {
    const known = await readReference(database)
    const now = new Set(expected)
    for (const id of known) {
      if (ran.has(fileOf(id)) && !now.has(id) && results.tests.get(id)?.state !== 'failed') {
        problems.push(`${id}: in compat/reference, but it did not run`)
      }
    }
    for (const id of now) {
      if (!known.has(id)) {
        problems.push(`${id}: passes, but is not in compat/reference`)
      }
    }
  }

  await report(`## Real Payload on ${database}\n`)
  await table(results)
  await report('')
  for (const suite of new Set(found.map(suiteOf))) {
    if (ignored.has(suite)) {
      await report(`- not run, ${suite}: ${ignored.get(suite)}`)
    }
  }
  for (const { reason, tests } of exclusions) {
    await report(`- excluded, ${tests.length === 1 ? tests[0] : `${tests.length} entries`}: ${reason}`)
  }
  for (const test of results.tests.values()) {
    if (test.flaky) {
      await report(`\nPassed only after a retry: ${test.id}`)
    }
  }
  await finish(problems)
}

const chooseFiles = async () => {
  if (suites.length || !area) {
    return selectFiles(suites)
  }
  const { owners } = await readAreas()
  const files = await findFiles()
  const tested = new Set(files.map(suiteOf))
  for (const [suite, owner] of owners) {
    if (owner === area && !tested.has(suite)) {
      console.log(`not run  ${suite}: Payload has no integration tests for it`)
    }
  }
  return files.filter((file) => owners.get(suiteOf(file)) === area)
}

const tryOut = async (target: Target = 'cargohold') => {
  await prepare()
  const files = await chooseFiles()
  const unreachable = await readUnreachable(database)
  const results = await runSuites({
    database,
    files,
    jobs,
    retry: Number(options.retry ?? 0),
    skip: target === 'mixed' ? [...unreachable.keys()] : [],
    target,
  })
  const known = await readReference(database)
  for (const [file, reason] of results.notRun) {
    console.log(`not run  ${file}: ${reason}`)
  }
  for (const test of results.tests.values()) {
    if (test.state === 'failed' && known.has(test.id)) {
      console.log(`failed   ${test.id}\n         ${firstLine(test.error)}`)
    }
    if (test.state === 'untouched' && known.has(test.id) && !unreachable.has(test.id)) {
      console.log(`failed   ${test.id}\n         ${untouched}`)
    }
  }
  for (const [file, error] of results.fileErrors) {
    console.log(`error    ${file}\n         ${firstLine(error)}`)
  }

  const passed = [...results.tests.values()]
    .filter((test) => test.state === 'passed' && known.has(test.id))
    .map(({ id }) => id)
  const ran = files.filter((file) => !results.notRun.has(file))
  const total = [...known].filter((id) => ran.includes(id.split(' > ')[0]!))
  const missing = total.filter((id) => !passed.includes(id))
  console.log(`\n${passed.length} of ${total.length} tests that pass on real Payload pass here too`)
  console.log(
    `${missing.filter((id) => unreachable.has(id)).length} of the others cannot pass through the stand-in, see compat/unreachable`,
  )

  if (options.add) {
    if (!area) {
      throw new Error('--add needs --area')
    }
    const lists = await readPassLists()
    const list = lists.find((candidate) => candidate.area === area) ?? {
      area,
      database,
      lines: database === 'postgres' ? [] : [`# database: ${database}`],
      tests: [],
    }
    await writePassList(list, passed)
    console.log(`compat/pass/${area}.txt has the passing tests now`)
  }
  process.exit(missing.some((id) => !unreachable.has(id)) ? 1 : 0)
}

const compare = async () => {
  await prepare()
  const files = await chooseFiles()
  const run = (target: Target) => runSuites({ database, files, jobs, target, transcript: true })
  const payload = await run('payload')
  const cargohold = await run('cargohold')
  const known = await readReference(database)
  const problems: string[] = []
  let same = 0

  for (const [file, reason] of cargohold.notRun) {
    console.log(`not run  ${file}: ${reason}`)
  }
  for (const [id, entries] of payload.transcripts) {
    const isTest = known.has(id)
    if (isTest && cargohold.tests.get(id)?.state !== 'passed') {
      continue
    }
    const differences = compareTranscripts(entries, cargohold.transcripts.get(id) ?? [])
    if (differences.length) {
      const more = differences.length > 5 ? `\n    and ${differences.length - 5} more` : ''
      problems.push(`${id}\n    ${differences.slice(0, 5).join('\n    ')}${more}`)
    } else {
      same++
    }
  }
  await report(`${same} tests got the same answers and rows from Payload and Cargohold`)
  await finish(problems)
}

const loopback = async () => {
  process.env.CARGOHOLD_TESTAPP = `${compatDir}/loopback.sh`
  await prepare()
  const files = await chooseFiles()
  const results = await runSuites({
    database,
    files,
    jobs,
    retry: Number(options.retry ?? 0),
    target: 'cargohold',
  })
  const ran = new Set(files)
  const known = [...(await readReference(database))].filter((id) => ran.has(id.split(' > ')[0]!))
  const failed = known
    .filter((id) => results.tests.get(id)?.state !== 'passed')
    .map((id) => {
      const file = id.split(' > ')[0]!
      const test = results.tests.get(id)
      const reason =
        test?.state === 'untouched'
          ? untouched
          : test?.error || results.fileErrors.get(file) || results.notRun.get(file)
      return { id, reason: firstLine(reason || 'did not run').replaceAll(payloadDir, '.') }
    })
  await report(
    `${known.length - failed.length} of ${known.length} tests pass through the stand-in with real Payload behind it`,
  )
  if (options.record) {
    for (const suite of new Set(files.map(suiteOf))) {
      await writeUnreachable(database, suite, failed.filter(({ id }) => suiteOf(id) === suite))
    }
    return finish([])
  }
  const unreachable = await readUnreachable(database)
  await finish(
    failed.filter(({ id }) => !unreachable.has(id)).map(({ id, reason }) => `${id}: ${reason}`),
  )
}

const random = async (compare: typeof compareRandomRequests | typeof compareRandomWrites = compareRandomRequests) => {
  await prepare()
  await writeDatabaseAdapter(database)
  if (options.ask) {
    const askOnce = compare === compareRandomWrites ? writeToBoth : askBoth
    console.log(JSON.stringify(await askOnce(suites[0]!, database, Number(options.seed), options.ask), null, 2))
    return finish([])
  }
  const ported = await portedApps()
  const problems: string[] = []
  await report(`## Random ${command === 'writes' ? 'writes' : 'requests'} to Payload and Cargohold on ${database}, seed ${options.seed}\n`)
  const { exclusions, purposes } = await readRandomRules(database)
  const onPurpose = new Map<Purpose, number>(purposes.map((purpose) => [purpose, 0]))
  const apps = suites.length ? [...suites] : [...ported].sort()
  const queue = [...Map.groupBy(apps, (app) => app.split('/')[0]).values()]
  const check = async (app: string) => {
    if (!ported.has(app)) {
      return report(`- not run, ${app}: it is not ported to Rust yet`)
    }
    if (exclusions.has(app)) {
      return report(`- not run, ${app}: ${exclusions.get(app)}`)
    }
    const result = await compare({
      app,
      database,
      purposes: purposes.filter(({ apps }) => apps?.includes(app) ?? true),
      seconds: Number(options.seconds),
      seed: Number(options.seed),
    })
    if (!result) {
      return report(`- not run, ${app}: all its collections have uploads`)
    }
    const { accepted, differences, documents, loggedIn, requests } = result
    if (!accepted) {
      return report(`- not run, ${app}: Payload accepted none of the ${requests} random writes`)
    }
    const unanswered = 'unanswered' in result ? result.unanswered : 0
    const answered = 'cases' in result ? `${accepted} of ${result.cases} rounds` : accepted
    result.onPurpose.forEach((count, purpose) => onPurpose.set(purpose, onPurpose.get(purpose)! + count))
    await report(
      `- ${app}: ${requests} requests ${loggedIn ? '' : 'without a login '}on ${documents} documents, ${answered} answered with success by Payload${unanswered ? `, ${unanswered} not answered by it` : ''}, ${differences.length} kinds of difference`,
    )
    if (accepted * 20 < ('cases' in result ? result.cases : requests)) {
      problems.push(`${app}: Payload accepted so little that this says nothing`)
    }
    for (const slug of 'stuck' in result ? result.stuck : []) {
      await report(`- not run, ${app}, ${slug}: Payload cannot delete its documents again or reset it`)
    }
    problems.push(
      ...differences
        .slice(0, 50)
        .map(({ asked, count, difference }) => `${app}, ${count} times: ${asked}\n    ${difference}`),
    )
    if (differences.length > 50) {
      problems.push(`${app}: ${differences.length - 50} rarer kinds of difference are not shown`)
    }
  }
  await Promise.all(
    Array.from({ length: jobs }, async () => {
      for (let group = queue.shift(); group; group = queue.shift()) {
        for (const app of group) {
          await check(app).catch((error) => problems.push(`${app}: ${error.message}`))
        }
      }
    }),
  )
  await report('\nRequests that differ on purpose:\n')
  for (const [{ area, reason }, count] of onPurpose) {
    await report(`- ${count}, ${area}: ${reason}`)
  }
  await finish(problems)
}

const pass = async () => {
  const lists = (await readPassLists())
    .filter((list) => !area || list.area === area)
    .filter((list) => !options.database || list.database === options.database)
  const problems: string[] = []

  for (const list of lists) {
    const known = await readReference(list.database)
    for (const test of list.tests) {
      if (!known.has(test)) {
        problems.push(`${list.area}: does not pass on real Payload, so it cannot count: ${test}`)
      }
    }
  }

  await report('## Payload tests that Cargohold passes\n')
  if (!lists.some((list) => list.tests.length)) {
    await report('Not run. No area has listed a test yet.')
    return finish(problems)
  }

  await prepare()
  await report('| area | database | listed | passed |\n| --- | --- | ---: | ---: |')
  for (const [name, group] of Map.groupBy(lists, (list) => list.database)) {
    const files = [...new Set(group.flatMap((list) => list.tests.map((test) => test.split(' > ')[0]!)))]
    const results = await runSuites({
      database: name,
      files,
      jobs,
      retry: Number(options.retry ?? 1),
      target: 'cargohold',
    })
    for (const list of group) {
      const failed = list.tests.filter((test) => results.tests.get(test)?.state !== 'passed')
      for (const test of failed) {
        const file = test.split(' > ')[0]!
        const result = results.tests.get(test)
        const reason =
          (result?.state === 'untouched' ? untouched : result?.error) ??
          results.fileErrors.get(file) ??
          results.notRun.get(file) ??
          'did not run'
        problems.push(`${list.area}: ${test}: ${firstLine(reason)}`)
      }
      await report(
        `| ${list.area} | ${name} | ${list.tests.length} | ${list.tests.length - failed.length} |`,
      )
    }
    for (const test of results.tests.values()) {
      if (test.flaky) {
        await report(`\nPassed only after a retry: ${test.id}`)
      }
    }
  }
  await finish(problems)
}

const config = async () => {
  await prepare()
  const files = (await findConfigs()).filter(
    (file) => !suites.length || suites.some((name) => file === name || file.startsWith(`${name}/`)),
  )
  const problems = await checkRecorded()
  const differences = await compareApps(files, {
    checkPorted: options.ported,
    isSaved: options.saved,
    jobs,
  })
  for (const [app, lines] of [...differences].sort()) {
    const more = lines.length > 10 ? `\n    and ${lines.length - 10} more` : ''
    if (lines.length) {
      problems.push(`${app}\n    ${lines.slice(0, 10).join('\n    ')}${more}`)
    }
  }
  for (const [app, error] of await startPortedApps()) {
    problems.push(`${app} does not start: ${error}`)
  }
  const same = [...differences.values()].filter((lines) => !lines.length).length
  await report(`${same} of ${differences.size} test apps have the finished config, types and GraphQL schema of Payload`)
  await finish(problems)
}

const services = async () => {
  await fetchPayload()
  const names = [
    ...({ mongodb: ['mongodb', 'mongot'], postgres: ['postgres'] }[database] ?? []),
    'azure-storage',
    'google-cloud-storage',
    'localstack',
    'redis',
    'vercel-blob',
  ]
  await $`docker compose -f ${payloadDir}/test/docker-compose.yml -f ${compatDir}/services.yml up -d --wait --quiet-pull ${names}`
  if (database === 'mongodb') {
    const wiredTigerEngineRuntimeConfig = 'file_manager=(close_idle_time=5,close_scan_interval=2,close_handle_minimum=500)'
    const command = `db.adminCommand(${JSON.stringify({ setParameter: 1, wiredTigerEngineRuntimeConfig })})`
    await $`docker exec mongodb-payload-test mongosh mongodb://payload:payload@127.0.0.1/admin --quiet --eval ${command}`
  }
  await fetch('http://localhost:4566/payload-bucket', { method: 'PUT' })
  for (const name of ['gcs-upload-sessions', 'payload-bucket']) {
    await fetch('http://localhost:4443/storage/v1/b?project=test', { body: JSON.stringify({ name }), method: 'POST' })
  }
}

const commands: Record<string, () => Promise<void>> = {
  compare,
  config,
  fetch: fetchPayload,
  lock: () => fetchPayload({ updateLock: true }),
  loopback,
  mixed: () => tryOut('mixed'),
  pass,
  random: () => random(),
  reference,
  services,
  try: () => tryOut(),
  update: pinNewest,
  writes: () => random(compareRandomWrites),
}

if (!command || !commands[command]) {
  console.log(usage)
  process.exit(command ? 1 : 0)
}

await commands[command]()
