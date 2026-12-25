import { cp, mkdir, readFile, rm } from 'node:fs/promises'
import path from 'node:path'

import { databasePrefix, payloadDir } from '../../compat/src/checkout.ts'
import { createDatabase } from '../../compat/src/database.ts'
import { suiteOf } from '../../compat/src/lists.ts'
import { findFiles, split } from '../../compat/src/suites.ts'

const root = path.resolve(import.meta.dir, '../..')
const folder = path.join(root, 'target/recordings')
const overlay = path.join(payloadDir, 'test/__recorder')
const jobs = Number(process.env.JOBS ?? 4)

const configs = (await readFile(path.join(import.meta.dir, 'testapps.txt'), 'utf8')).trim()
const folders = new Set(configs.split('\n').map((config) => config.split('/')[0]))
const wanted = process.argv.slice(2)
const files = (await findFiles()).filter((file) => {
  const suite = suiteOf(file)
  return wanted.length ? wanted.includes(suite) : folders.has(suite)
})

await mkdir(overlay, { recursive: true })
await cp(path.join(import.meta.dir, 'record.vitest.ts'), path.join(overlay, 'vitest.config.ts'))
await cp(path.join(root, 'packages/recorder/src/index.ts'), path.join(overlay, 'recorder.ts'))
const old = wanted.length ? wanted.flatMap((suite) => [suite, `${suite}.jsonl`]) : ['']
for (const name of old) {
  await rm(path.join(folder, name), { force: true, recursive: true })
}
await mkdir(folder, { recursive: true })

const codes = await Promise.all(
  (await split(files, jobs)).map(async (part, index) => {
    if (!part.length) {
      return 0
    }
    const log = Bun.file(path.join(folder, `${index}.log`))
    await rm(log.name!, { force: true })
    const vitest = ['node_modules/vitest/vitest.mjs', 'run', '--root', '.', '--project', 'int']
    const config = ['--config', 'test/__recorder/vitest.config.ts']
    const child = Bun.spawn(
      ['node', ...vitest, ...config, ...part.map((file) => path.join(payloadDir, 'test', file))],
      {
        cwd: payloadDir,
        env: {
          ...process.env,
          ...(await createDatabase('postgres', `${databasePrefix}_record_${index}`, folder)),
          AWS_ACCESS_KEY_ID: 'localstack',
          AWS_ENDPOINT_URL: 'http://127.0.0.1:4566',
          AWS_REGION: 'us-east-1',
          AWS_SECRET_ACCESS_KEY: 'localstack',
          CI: '',
          DISABLE_LOGGING: 'true',
          NODE_OPTIONS: '--no-deprecation --no-experimental-strip-types --max-old-space-size=8192',
          PAYLOAD_DATABASE: 'postgres',
          RECORDER_CONFIGS: configs,
          RECORDER_FOLDER: folder,
          REDIS_URL: 'redis://127.0.0.1:6379',
        },
        stderr: log,
        stdout: log,
      },
    )
    return child.exited
  }),
)
console.log(`${files.length} files, Vitest ended with ${codes.join(', ')}. The logs are in ${folder}`)
