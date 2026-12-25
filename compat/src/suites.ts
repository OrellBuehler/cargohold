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

const configOf = async (file: string) => {
  const source = await readFile(path.join(payloadDir, 'test', file), 'utf8')
  const config = source.match(/test\.suite\([^{]*\{[^}]*?config:\s*['"]([^'"]+)['"]/)?.[1]
  return config && path.join(path.dirname(file), config)
}

const portedApps = async () => {
  const binary = process.env.CARGOHOLD_TESTAPP
  if (!binary) {
    throw new Error('CARGOHOLD_TESTAPP has to be the path of the cargohold-testapp program')
  }
  return new Set<string>(await $`${binary} --list`.json())
}

export const split = async (files: string[], jobs: number) => {
  const timings = await readTimings()
  const suites = Map.groupBy(files, suiteOf)
  const parts = Array.from({ length: jobs }, () => ({ files: [] as string[], seconds: 0 }))
  const cost = (suite: string) => timings[suite] ?? 10 * suites.get(suite)!.length
  for (const suite of [...suites.keys()].sort((a, b) => cost(b) - cost(a) || (a < b ? -1 : 1))) {
    const part = parts.reduce((least, next) => (next.seconds < least.seconds ? next : least))
    part.files.push(...suites.get(suite)!)
    part.seconds += cost(suite)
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

const environment = {
  AWS_ACCESS_KEY_ID: 'localstack',
  AWS_ENDPOINT_URL: 'http://127.0.0.1:4566',
  AWS_REGION: 'us-east-1',
  AWS_SECRET_ACCESS_KEY: 'localstack',
  DISABLE_LOGGING: 'true',
  NODE_NO_WARNINGS: '1',
  NODE_OPTIONS: '--no-deprecation --no-experimental-strip-types --max-old-space-size=8192',
  REDIS_URL: 'redis://127.0.0.1:6379',
}

export const runSuites = async ({
  database,
  files,
  jobs,
  retry = 0,
  target,
  transcript = false,
}: {
  database: string
  files: string[]
  jobs: number
  retry?: number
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
        results.notRun.set(file, 'it starts no app')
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
        const touched = new Set((await readLines<Entry>(touchedFile)).map(idOf))
        for (const test of lines.filter((line) => line.type === 'test')) {
          if (test.state === 'passed' && !touched.has(test.id.replace(/ #\d+$/, ''))) {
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
