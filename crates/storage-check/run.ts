import { $ } from 'bun'
import { cp, mkdir, readdir, readFile, rm } from 'node:fs/promises'
import path from 'node:path'

import { fetchPayload, installOverlay, payloadDir, repositoryDir } from '../../compat/src/checkout.ts'
import { createDatabase } from '../../compat/src/database.ts'
import { readReference, suiteOf } from '../../compat/src/lists.ts'
import { findFiles, split } from '../../compat/src/suites.ts'

const usage = `bun crates/storage-check/run.ts <command>

  schema [config...]   compare the tables Payload and Cargohold build for Payload's test configs,
                       PAYLOAD_DATABASE can name any entry of test/dbAdapters.ts
  writes [config...]   make the same random writes with Payload's storage and with Cargohold's and
                       compare every answer and every stored row, PAYLOAD_DATABASE as above
  tests [suite...]     run Payload's suites with Payload working on Cargohold's storage

PAYLOAD_DATABASE     sqlite or mongodb instead of postgres, writes compares the indexes of MongoDB too
STORAGE_CHECK_SEED   other random writes, STORAGE_CHECK_STEPS sets how many per config (80),
                     STORAGE_CHECK_BLOCKS_AS_JSON keeps the blocks in one column
STORAGE_CHECK_TEST   only run the tests whose name matches
STORAGE_CHECK_LOG    write every call of the storage and its answer to this file
STORAGE_CHECK_SQL    write every SQL statement to compat/.payload/.storage-check/tests-<n>.log`

const kind = process.env.PAYLOAD_DATABASE ?? 'postgres'
const database = ['sqlite', 'mongodb'].find((name) => kind.startsWith(name)) ?? 'postgres'
const [command, ...names] = process.argv.slice(2)
const testDir = path.join(payloadDir, 'test')
const outputDir = path.join(payloadDir, '.storage-check')

const prepare = async () => {
  await fetchPayload()
  await installOverlay()
  const target = path.join(testDir, '__storage_check')
  await rm(target, { force: true, recursive: true })
  await cp(path.join(import.meta.dir, 'payload'), target, { recursive: true })
  await $`cargo build -q -p cargohold-storage-check`.cwd(repositoryDir)
  if (database === 'mongodb') {
    // The server keeps the files of dropped collections open, until it has too many
    const settings = {
      maxNumActiveUserIndexBuilds: 20,
      minSnapshotHistoryWindowInSeconds: 0,
      wiredTigerEngineRuntimeConfig:
        'file_manager=(close_idle_time=5,close_scan_interval=2,close_handle_minimum=500)',
    }
    for (const [name, value] of Object.entries(settings)) {
      const command = `db.adminCommand(${JSON.stringify({ setParameter: 1, [name]: value })})`
      await $`docker exec mongodb-payload-test mongosh mongodb://payload:payload@127.0.0.1/admin --eval ${command}`.quiet()
    }
  }
  await mkdir(outputDir, { recursive: true })
  await rm(program, { force: true })
  await cp(path.join(repositoryDir, 'target/debug/cargohold-storage-check'), program)
}

const program = path.join(outputDir, 'program')

const vitest = async (files: string[], name: string, environment: Record<string, string>) => {
  const log = path.join(outputDir, `${name}.log`)
  const results = path.join(outputDir, `${name}.jsonl`)
  await rm(log, { force: true })
  await rm(results, { force: true })
  await Bun.spawn(
    [
      'node',
      'node_modules/vitest/vitest.mjs',
      'run',
      '--config',
      'test/__storage_check/vitest.config.ts',
      '--root',
      '.',
      '--project',
      'int',
      ...(process.env.STORAGE_CHECK_TEST ? ['-t', process.env.STORAGE_CHECK_TEST] : []),
      ...files.map((file) => path.join(testDir, file)),
    ],
    {
      cwd: payloadDir,
      env: {
        ...process.env,
        CARGOHOLD_RESULTS: results,
        CI: '',
        DISABLE_LOGGING: 'true',
        NODE_NO_WARNINGS: '1',
        NODE_OPTIONS:
          '--no-deprecation --no-experimental-strip-types --max-old-space-size=8192',
        PAYLOAD_DATABASE: kind,
        ...environment,
      },
      stderr: Bun.file(log),
      stdout: Bun.file(log),
    },
  ).exited
  return (await readFile(results, 'utf8').catch(() => ''))
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line))
}

const findConfigs = async () => {
  const files = [...new Bun.Glob('**/config*.ts').scanSync({ cwd: testDir })]
  return files
    .filter((file) => !/node_modules|__|evals\/|\.d\.ts$|\.spec\.ts$/.test(file))
    .filter((file) => !names.length || names.some((name) => file.startsWith(name)))
    .sort()
}

const compareSchemas = async () => {
  await prepare()
  const configs = await findConfigs()
  const dumps = path.join(outputDir, 'schemas')
  await rm(dumps, { force: true, recursive: true })
  const jobs = Math.min(3, configs.length)
  const parts = Array.from({ length: jobs }, (_, job) =>
    configs.filter((_, index) => index % jobs === job),
  )
  const results = await Promise.all(
    parts.map((part, index) =>
      vitest(['__storage_check/schema.int.spec.ts'], `schema-${index}`, {
        STORAGE_CHECK_CONFIGS: part.join(','),
        STORAGE_CHECK_OUTPUT: dumps,
      }),
    ),
  )
  for (const line of results.flat()) {
    if (line.error) {
      console.log(`not read  ${line.id ?? line.file ?? ''}\n    ${line.error.split('\n')[0]}`)
    }
  }
  const files = (await readdir(dumps)).sort().map((file) => path.join(dumps, file))
  const { exitCode } = await $`${program} schema ${files}`.nothrow()
  process.exit(exitCode)
}

const compareWrites = async () => {
  await prepare()
  const configs = await findConfigs()
  const jobs = Math.min(3, configs.length)
  const output = path.join(outputDir, 'writes.jsonl')
  await rm(output, { force: true })
  const results = await Promise.all(
    Array.from({ length: jobs }, async (_, job) => {
      const [own, other] = await Promise.all(
        ['own', 'other'].map((name) =>
          createDatabase(database, `storage_check_${name}_${job}`, outputDir),
        ),
      )
      return vitest(['__storage_check/writes.int.spec.ts'], `writes-${job}`, {
        ...own,
        PAYLOAD_FORCE_DRIZZLE_PUSH: 'true',
        STORAGE_CHECK_CONFIGS: configs.filter((_, index) => index % jobs === job).join(','),
        STORAGE_CHECK_OTHER_URL: Object.values(other!)[0]!,
        STORAGE_CHECK_OUTPUT: output,
        STORAGE_CHECK_PROGRAM: program,
      })
    }),
  )
  const lines = results.flat()
  const failed = lines.filter(({ error }) => error)
  for (const { error, file, id } of failed) {
    console.log(`differs  ${id?.split(' > ')[1] ?? file}\n${error}\n`)
  }
  const reports = (await readFile(output, 'utf8').catch(() => ''))
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line))
  for (const { file, skipped } of reports.filter(({ skipped }) => skipped)) {
    console.log(`skipped  ${file}: ${skipped}`)
  }
  const same = reports.filter(({ writes }) => writes)
  const sum = (key: string) => same.reduce((total, report) => total + report[key], 0)
  console.log(
    `${same.length} of ${lines.filter(({ type }) => type === 'test').length} configs store the same, ` +
      `${sum('writes')} writes, ${sum('refused')} of them refused by both`,
  )
  process.exit(failed.length ? 1 : 0)
}

const runTests = async () => {
  await prepare()
  const files = (await findFiles()).filter(
    (file) => names.includes(file) || names.includes(suiteOf(file)),
  )
  const parts = (await split(files, 4)).filter((part) => part.length)
  const lines = await Promise.all(
    parts.map(async (part, index) => {
      const url = await createDatabase(database, `storage_check_${index}`, outputDir)
      return vitest(part, `tests-${index}`, {
        ...url,
        PAYLOAD_DROP_DATABASE: 'true',
        STORAGE_CHECK_PROGRAM: program,
      })
    }),
  )
  const reference = await readReference(database)
  const tests = lines.flat().filter(({ type }) => type === 'test')
  const passed = new Set(tests.filter(({ state }) => state === 'passed').map(({ id }) => id))
  const errors = new Map(lines.flat().map(({ id, error, file }) => [id ?? file, error]))
  const skipped = new Set(tests.filter(({ state }) => state === 'skipped').map(({ id }) => id))
  const expected = [...reference]
    .filter((id) => files.includes(id.split(' > ')[0]!))
    .filter((id) => !process.env.STORAGE_CHECK_TEST || !skipped.has(id))
  const missing = expected.filter((id) => !passed.has(id))
  for (const id of missing) {
    console.log(`failed  ${id}\n    ${(errors.get(id) ?? 'did not run').split('\n')[0].slice(0, 300)}`)
  }
  for (const { error, file, type } of lines.flat()) {
    if (type !== 'test' && error) {
      console.log(`error   ${file ?? ''}\n    ${error.split('\n')[0].slice(0, 300)}`)
    }
  }
  console.log(`${expected.length - missing.length} of ${expected.length} tests pass`)
  process.exit(missing.length ? 1 : 0)
}

switch (command) {
  case 'tests':
    await runTests()
    break
  case 'schema':
    await compareSchemas()
    break
  case 'writes':
    await compareWrites()
    break
  default:
    console.log(usage)
    process.exit(command ? 1 : 0)
}
