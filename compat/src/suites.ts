import { $, Glob } from 'bun'
import { appendFileSync } from 'node:fs'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import path from 'node:path'

import { compatDir, databasePrefix, payloadDir, resultsDir } from './checkout.ts'
import { createDatabase } from './database.ts'
import type { Entry } from './compare.ts'
import { suiteOf } from './lists.ts'

export type Target = 'cargohold' | 'mixed' | 'payload'

export type TestResult = {
  duration: number
  error?: string
  flaky?: boolean
  id: string
  state: 'failed' | 'passed' | 'pending' | 'skipped' | 'todo' | 'untouched'
}

export type Results = {
  durations: Map<string, number>
  fileErrors: Map<string, string>
  notRun: Map<string, string>
  tests: Map<string, TestResult>
  transcripts: Map<string, Entry[]>
}

const timingsFile = path.join(compatDir, 'timings.json')

export const readTimings = async (): Promise<Record<string, number>> =>
  JSON.parse(await readFile(timingsFile, 'utf8').catch(() => '{}'))

export const writeTimings = async (durations: Map<string, number>) => {
  const timings = await readTimings()
  for (const [suite, duration] of durations) {
    timings[suite] = Math.ceil(duration / 1000)
  }
  const sorted = Object.fromEntries(Object.entries(timings).sort(([a], [b]) => (a < b ? -1 : 1)))
  await writeFile(timingsFile, JSON.stringify(sorted, null, 2) + '\n')
}

export const findFiles = async () => {
  const files: string[] = []
  for await (const file of new Glob('**/*int.spec.ts').scan({ cwd: path.join(payloadDir, 'test') })) {
    if (!file.includes('node_modules')) {
      files.push(file)
    }
  }
  return files.sort()
}

const valueOf = (source: string, name: string, pattern: string) =>
  source.match(new RegExp(`const ${name}\\b.*=\\s*(${pattern})`))?.[1]

export const configIn = (source: string): string | undefined => {
  const text = `'[^']*'|"[^"]*"|\`[^\`]*\``
  const object = '\\{[^}]*\\}'
  let options = source.match(new RegExp(`test\\.suite\\(\\s*(?:${text}),\\s*(${object}|\\w+)`))?.[1]
  if (options && !options.startsWith('{')) {
    options = valueOf(source, options, object)
  }
  if (!options) {
    throw new Error('the options of test.suite are written in a way the harness cannot read')
  }
  const config = options.match(new RegExp(`\\bconfig:\\s*(${text}|\\w+)`))?.[1]
  if (!config) {
    return undefined
  }
  const quoted = /^['"`]/.test(config) ? config : valueOf(source, config, text)
  if (!quoted) {
    throw new Error('the config of test.suite is written in a way the harness cannot read')
  }
  return quoted.slice(1, -1)
}

const configOf = async (file: string) => {
  const source = await readFile(path.join(payloadDir, 'test', file), 'utf8')
  let config: string | undefined
  try {
    config = configIn(source)
  } catch (error) {
    throw new Error(`${file}: ${(error as Error).message}`)
  }
  return config && path.join(path.dirname(file), config)
}

export const portedApps = async () => {
  const binary = process.env.CARGOHOLD_TESTAPP
  if (!binary) {
    throw new Error('CARGOHOLD_TESTAPP has to be the path of the cargohold-testapp program')
  }
  return new Set<string>(await $`${binary} --list`.json())
}

const usesSharedBuckets = (suite: string) =>
  ['plugin-cloud-storage', 'plugin-import-export'].includes(suite) || suite.startsWith('storage-')

const groupOf = (file: string) => (usesSharedBuckets(suiteOf(file)) ? 'storage' : suiteOf(file))

export const split = async (files: string[], jobs: number) => {
  const timings = await readTimings()
  const groups = Map.groupBy(files, groupOf)
  const costs = new Map(
    [...groups].map(([group, members]) => [
      group,
      [...new Set(members.map(suiteOf))].reduce(
        (sum, suite) =>
          sum + (timings[suite] ?? 10 * members.filter((file) => suiteOf(file) === suite).length),
        0,
      ),
    ]),
  )
  const parts = Array.from({ length: jobs }, () => ({ files: [] as string[], seconds: 0 }))
  for (const [group, cost] of [...costs].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))) {
    const part = parts.reduce((least, next) => (next.seconds < least.seconds ? next : least))
    part.files.push(...groups.get(group)!)
    part.seconds += cost
  }
  return parts.map((part) => part.files)
}

const readLines = async <T>(file: string): Promise<T[]> =>
  (await readFile(file, 'utf8').catch(() => ''))
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line))

const idOf = ({ test, testPath }: { test: string; testPath: string }) =>
  [path.relative(path.join(payloadDir, 'test'), testPath), test]
    .join(' > ')
    .replaceAll(payloadDir, '.')
    .replace(/\s+/g, ' ')
    .trim()

export const environment = {
  AWS_ACCESS_KEY_ID: 'localstack',
  AWS_ENDPOINT_URL: 'http://127.0.0.1:4566',
  AWS_REGION: 'us-east-1',
  AWS_SECRET_ACCESS_KEY: 'localstack',
  DISABLE_LOGGING: 'true',
  NODE_NO_WARNINGS: '1',
  NODE_OPTIONS: '--no-deprecation --no-experimental-strip-types --max-old-space-size=8192',
  REDIS_URL: 'redis://127.0.0.1:6379',
  S3_ACCESS_KEY_ID: 'payloadAccessKey',
  S3_BUCKET: 'payload-bucket',
  S3_ENDPOINT: 'http://localhost:4566',
  S3_FORCE_PATH_STYLE: 'true',
  S3_REGION: 'us-east-1',
  S3_SECRET_ACCESS_KEY: 'alwiejglaiwhewlihgawe',
}

export const runSuites = async ({
  database,
  files,
  jobs,
  retry = 0,
  skip = [],
  target,
  transcript = false,
}: {
  database: string
  files: string[]
  jobs: number
  retry?: number
  skip?: string[]
  target: Target
  transcript?: boolean
}): Promise<Results> => {
  const results: Results = {
    durations: new Map(),
    fileErrors: new Map(),
    notRun: new Map(),
    tests: new Map(),
    transcripts: new Map(),
  }

  let selected = files
  if (target !== 'payload' || transcript) {
    const ported = await portedApps()
    selected = []
    for (const file of files) {
      const config = await configOf(file)
      const app = config?.replace(/\.[jt]s$/, '').replace(/\/config$/, '')
      if (!app) {
        results.notRun.set(file, 'it starts no app from a config file')
      } else if (!ported.has(app)) {
        results.notRun.set(file, `${app} is not ported to Rust yet`)
      } else {
        selected.push(file)
      }
    }
  }

  const folder = path.join(resultsDir, `${target}-${database}`)
  await rm(folder, { force: true, recursive: true })
  await mkdir(folder, { recursive: true })

  const skipFile = path.join(folder, 'skip.txt')
  await writeFile(skipFile, skip.join('\n'))

  const parts = (await split(selected, jobs)).filter((part) => part.length)
  await Promise.all(
    parts.map(async (part, index) => {
      const name = `${databasePrefix}_${target}_${index}`
      const output = path.join(folder, `${index}.jsonl`)
      const log = path.join(folder, `${index}.log`)
      const touchedFile = path.join(folder, `${index}.touched.jsonl`)
      const transcriptFile = path.join(folder, `${index}.transcript.jsonl`)
      const child = Bun.spawn(
        [
          'node',
          'node_modules/vitest/vitest.mjs',
          'run',
          '--config',
          'test/__cargohold/vitest.config.ts',
          '--root',
          '.',
          '--project',
          'int',
          ...part.map((file) => path.join(payloadDir, 'test', file)),
        ],
        {
          cwd: payloadDir,
          env: {
            ...process.env,
            ...environment,
            ...(await createDatabase(database, name, folder)),
            CARGOHOLD_RESULTS: output,
            CARGOHOLD_RETRY: String(retry),
            CARGOHOLD_SKIP: skipFile,
            CARGOHOLD_TARGET: target,
            CARGOHOLD_TOUCHED: target === 'payload' ? '' : touchedFile,
            CARGOHOLD_TRANSCRIPT: transcript ? transcriptFile : '',
            CI: '',
            PAYLOAD_DATABASE: database,
          },
          stderr: Bun.file(log),
          stdout: Bun.file(log),
        },
      )
      const code = await child.exited
      const lines = await readLines<any>(output)

      for (const line of lines) {
        if (line.type === 'test') {
          results.tests.set(line.id, line)
        } else if (line.type === 'file') {
          const suite = suiteOf(line.file)
          results.durations.set(suite, (results.durations.get(suite) ?? 0) + line.duration)
          if (line.error) {
            results.fileErrors.set(line.file, line.error)
          }
        } else if (line.error) {
          results.fileErrors.set(`errors outside of tests, part ${index}`, line.error)
        }
      }

      if (target !== 'payload') {
        const calls = await readLines<{ missing: boolean; test: string; testPath: string }>(touchedFile)
        const touched = new Set(calls.map(idOf))
        const missing = new Set(calls.filter((call) => call.missing).map(idOf))
        for (const test of lines.filter((line) => line.type === 'test')) {
          const id = test.id.replace(/ #\d+$/, '')
          if (test.state === 'passed' && missing.has(id)) {
            test.state = 'failed'
            test.error = 'Cargohold answered "is not implemented yet" during this test'
          } else if (target === 'cargohold' && test.state === 'passed' && !touched.has(id)) {
            test.state = 'untouched'
          }
        }
      }

      if (transcript) {
        for (const entry of await readLines<Entry>(transcriptFile)) {
          const id = idOf(entry)
          results.transcripts.set(id, [...(results.transcripts.get(id) ?? []), entry])
        }
      }

      const seen = new Set(lines.filter((line) => line.type === 'file').map((line) => line.file))
      for (const file of part) {
        if (!seen.has(file)) {
          results.fileErrors.set(file, `did not run, Vitest stopped with ${code}, see ${log}`)
        }
      }
      if (!lines.some((line) => line.type === 'end')) {
        appendFileSync(log, `\nVitest stopped early with exit code ${code}\n`)
      }
    }),
  )

  return results
}
