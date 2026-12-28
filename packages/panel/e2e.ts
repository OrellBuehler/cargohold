import { $ } from 'bun'
import { existsSync } from 'node:fs'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { parseArgs } from 'node:util'

import { createDatabase } from '../../compat/src/database.ts'

const { positionals, values: options } = parseArgs({
  allowPositionals: true,
  options: {
    add: { default: false, type: 'boolean' },
    database: { type: 'string' },
    grep: { type: 'string' },
    jobs: { default: '3', type: 'string' },
    pass: { type: 'string' },
    port: { default: '3300', type: 'string' },
    retries: { default: '2', type: 'string' },
    server: { default: 'payload', type: 'string' },
    work: { default: path.join(import.meta.dir, '.e2e'), type: 'string' },
  },
})

const isCargohold = options.server === 'cargohold'
const database = options.database ?? (isCargohold ? 'postgres' : 'mongodb')
const testapp = path.resolve(
  process.env.CARGOHOLD_TESTAPP ??
    path.join(import.meta.dir, '../../target/debug/cargohold-testapp'),
)

const checkout = path.resolve(
  process.env.PAYLOAD_CHECKOUT ?? path.join(import.meta.dir, '../../compat/.payload'),
)

const exclusions = Bun.TOML.parse(
  await Bun.file(path.join(import.meta.dir, 'excluded.toml')).text(),
) as { excluded: { database?: string; reason: string; server?: string; tests: string[] }[] }
const patterns = exclusions.excluded
  .filter((entry) => (entry.database ?? database) === database)
  .filter((entry) => (entry.server ?? options.server) === options.server)
  .flatMap(({ tests }) => tests)
const leftOut = [
  '@visual',
  ...patterns
    .filter((pattern) => pattern.includes(' > '))
    .map((pattern) =>
      pattern.replace(/[.*+?^{}()|[\]\\]|\$(?!$)/g, '\\$&').replaceAll(' > ', ' '),
    ),
].join('|')

const passFile = options.pass && path.resolve(options.pass)
const passList = passFile ? (await readFile(passFile, 'utf8').catch(() => '')).split('\n') : []
const listed = new Set(passList.filter((line) => line && !line.startsWith('#')))
const onlyListed = passFile && !options.add

const suites = [
  'versions',
  'dashboard',
  'admin/e2e/list-view:4',
  'admin/e2e/general:3',
  'a11y:3',
  'admin/e2e/document-view:2',
  'group-by:2',
  'bulk-edit',
  'admin/e2e/drawer',
  'admin/e2e/sidebar-tabs',
  'admin/e2e/tooltip',
  'admin-root',
  'admin-routing',
  'base-path',
  'embed',
  'field-error-states',
  'i18n',
  'server-url',
]

const suiteOf = (id: string) => {
  const folder = path.dirname(id.split(' > ')[0]!)
  return suites.find((suite) => `${folder}/`.startsWith(`${suite.split(':')[0]}/`)) ?? folder
}

type Result = { error?: string; id: string; state: 'failed' | 'passed' | 'skipped' }

const collect = (suite: any, titles: string[], results: Result[]) => {
  const names = suite.title && !suite.title.endsWith('.ts') ? [...titles, suite.title] : titles
  for (const spec of suite.specs ?? []) {
    const last = spec.tests[0]?.results.at(-1)
    const id = [suite.file, ...names, spec.title].join(' > ')
    results.push({
      error: last?.error?.message,
      id,
      state:
        spec.tests[0]?.status === 'skipped' || !last ? 'skipped' : spec.ok ? 'passed' : 'failed',
    })
  }
  for (const inner of suite.suites ?? []) {
    collect(inner, names, results)
  }
}

const waitUntilReady = async (server: Bun.Subprocess, log: string) => {
  for (let i = 0; i < 240; i++) {
    if (server.exitCode !== null) {
      break
    }
    if ((await readFile(log, 'utf8').catch(() => '')).includes(' is ready on port ')) {
      return
    }
    await Bun.sleep(500)
  }
  server.kill()
  throw new Error(`The server did not start, see ${log}`)
}

const ownConfig = (suite: string) => {
  const file = path.join(suite, 'config.ts')
  const isNested = suite.includes('/') && existsSync(path.join(checkout, 'test', file))
  return isNested ? file.slice(file.indexOf('/') + 1) : undefined
}

const run = async (target: string, index: number): Promise<Result[]> => {
  const [app, shard] = target.split(':') as [string, string?]
  const [suite, configFile = ownConfig(app)] = app.split('#') as [string, string?]
  const folder = suite.split('/')[0]!
  const port = String(Number(options.port) + index)
  const name = target.replace(/\W+/g, '_')
  const work = path.resolve(options.work, name)

  await rm(work, { force: true, recursive: true })
  await mkdir(work, { recursive: true })
  const env = {
    ...process.env,
    ...(await createDatabase(database, `panel_${name}`, work)),
    CARGOHOLD_TESTAPP: isCargohold ? testapp : '',
    DISABLE_LOGGING: 'true',
    PANEL_RETRIES: options.retries,
    PANEL_WORK: work,
    PAYLOAD_CHECKOUT: checkout,
    PAYLOAD_DATABASE: database,
    PORT: port,
  }
  const log = path.join(work, 'server.log')
  const server = Bun.spawn(
    [path.join(import.meta.dir, 'reference.sh'), configFile ? `${folder}#${configFile}` : folder],
    { env, stderr: Bun.file(log), stdout: Bun.file(log) },
  )
  try {
    await waitUntilReady(server, log)
    const output = Bun.file(path.join(work, 'playwright.log'))
    const command = [
      'node',
      'node_modules/@playwright/test/cli.js',
      'test',
      '--config',
      `test/__panel-${port}/playwright.config.ts`,
      '--grep-invert',
      leftOut,
      ...(options.grep ? ['--grep', options.grep] : []),
      `test/${suite}/`,
    ]
    const settings = {
      cwd: checkout,
      env: {
        ...env,
        NODE_OPTIONS: '--no-deprecation --max-old-space-size=4096',
        PAYLOAD_FRAMEWORK: folder === 'admin-root' ? 'next' : 'tanstack-start',
      },
    }
    if (shard || onlyListed) {
      const [number, total] = (shard ?? '1/1').split('/').map(Number) as [number, number]
      const list = Bun.spawn([...command, '--list', '--reporter', 'list'], settings)
      const titles = new Set(
        [...(onlyListed ? listed : [])]
          .filter((id) =>
            positionals.length ? id.startsWith(`${suite}/`) : suiteOf(id).split(':')[0] === suite,
          )
          .map((id) => id.split(' > ').slice(1).join(' › ')),
      )
      const titleOf = (line: string) => line.split(' › ').slice(2).join(' › ')
      const tests = (await new Response(list.stdout).text())
        .split('\n')
        .filter((line) => line.startsWith('  ['))
        .map((line) => line.trim().replace(/(\.spec\.ts):\d+:\d+/, '$1'))
        .filter((line) => !onlyListed || titles.has(titleOf(line)))
      const missing = titles.difference(new Set(tests.map(titleOf)))
      if (missing.size && !options.grep) {
        throw new Error(`Listed, but not found: ${[...missing].join(', ')}`)
      }
      const size = Math.ceil(tests.length / total)
      const listFile = path.join(work, 'tests.txt')
      const files = [...new Bun.Glob(`${suite}/**/*.spec.ts`).scanSync(path.join(checkout, 'test'))]
      await writeFile(
        listFile,
        [
          ...files.map((file) => `${file} › no test has this name`),
          ...tests.slice((number - 1) * size, number * size),
        ].join('\n'),
      )
      command.push('--test-list', listFile)
    }
    await Bun.spawn(command, { ...settings, stderr: output, stdout: output }).exited
    await Bun.write(
      path.join(work, 'notes.json'),
      await (await fetch(`http://localhost:${port}/__reference/notes`)).text(),
    )
    const report = await Bun.file(path.join(work, 'results.json')).json()
    const results: Result[] = []
    for (const inner of report.suites) {
      collect(inner, [], results)
    }
    if (!results.length) {
      throw new Error(`No tests ran, see ${work}/playwright.log`)
    }
    for (const { message } of report.errors ?? []) {
      results.push({ error: message, id: `${suite} > outside of tests`, state: 'failed' })
    }
    return results
  } finally {
    server.kill()
  }
}

const wanted = positionals.length
  ? positionals
  : listed.size
    ? [...new Set([...listed].map(suiteOf))]
    : suites

const included = wanted.filter((target) => {
  if (patterns.includes(target.split(/[:#]/)[0]!)) {
    console.log(`${target}: excluded`)
    return false
  }
  return true
})
const targets = included.flatMap((target) => {
  const [suite, shards] = target.split(':') as [string, string?]
  return shards && !shards.includes('/')
    ? Array.from({ length: Number(shards) }, (_, index) => `${suite}:${index + 1}/${shards}`)
    : [target]
})
const groupOf = (target: string) => (target.includes(':') ? target : target.split(/[/#]/)[0])
const queue = [...Map.groupBy(targets.entries(), ([, target]) => groupOf(target)).values()].sort(
  (a, b) => b.length - a.length,
)
const count = (results: Result[], state: Result['state']) =>
  results.filter((result) => result.state === state).length

const passed = new Set<string>()
let failed = false
await Promise.all(
  Array.from({ length: Number(options.jobs) }, async () => {
    let group: [number, string][] = []
    const following = () => group.shift() ?? (group = queue.shift() ?? []).shift()
    for (let next = following(); next; next = following()) {
      const [index, target] = next
      const started = Date.now()
      try {
        const results = await run(target, index)
        const problems = results.filter(({ state }) => state === 'failed')
        failed ||= !options.add && problems.length > 0
        for (const { id, state } of results) {
          if (state === 'passed') {
            passed.add(id)
          }
        }
        console.log(
          `${target}: ${count(results, 'passed')} passed, ${problems.length} failed, ${count(results, 'skipped')} skipped, ${Math.round((Date.now() - started) / 1000)} s`,
        )
        const causes = Map.groupBy(problems, ({ error }) =>
          Bun.stripANSI(error ?? '')
            .replace(/\s+/g, ' ')
            .slice(0, 400),
        )
        for (const [cause, tests] of causes) {
          console.log(`${tests.map(({ id }) => `  ✗ ${id}`).join('\n')}\n      ${cause}`)
        }
      } catch (error) {
        failed = true
        console.log(`${target}: ${error}`)
      }
    }
  }),
)
for (const index of targets.keys()) {
  const port = Number(options.port) + index
  await $`rm -rf ${checkout}/test/__panel-${port} ${checkout}/test/__overlay-${port}`.quiet()
}

if (passFile && options.add) {
  const comments = passList.filter((line) => line.startsWith('#'))
  const ids = [...new Set([...listed, ...passed])].sort()
  await Bun.write(passFile, `${[...comments, ...ids].join('\n')}\n`)
  console.log(`${ids.length - listed.size} tests added to ${options.pass}`)
}
process.exit(failed ? 1 : 0)
