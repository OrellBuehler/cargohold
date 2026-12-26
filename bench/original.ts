import { $ } from 'bun'
import { appendFile, cp, exists, readFile, rm, writeFile } from 'node:fs/promises'
import path from 'node:path'

import pin from '../compat/payload.json'

const version = process.env.PAYLOAD_VERSION ?? pin.version
const templates = path.resolve(import.meta.dir, '../compat/.payload/templates')

const settings = (databaseURL: string) => ({
  CRON_SECRET: 'cron-secret',
  DATABASE_URL: databaseURL,
  NEXT_PUBLIC_SERVER_URL: 'http://localhost:3000',
  NODE_OPTIONS: '--no-deprecation',
  PAYLOAD_SECRET: 'bench-secret',
  PREVIEW_SECRET: 'preview-secret',
})

export const environment = (databaseURL: string) => ({
  ...process.env,
  ...settings(databaseURL),
  NODE_ENV: undefined,
})

export const setUp = async (template: string, folder: string, databaseURL: string) => {
  if (await exists(path.join(folder, '.next/BUILD_ID'))) return

  await rm(folder, { force: true, recursive: true })
  await cp(path.join(templates, template), folder, {
    filter: (file) => !['.env', '.next', 'node_modules'].includes(path.basename(file)),
    recursive: true,
  })
  const manifestFile = path.join(folder, 'package.json')
  const manifest = (await readFile(manifestFile, 'utf8'))
    .replaceAll('workspace:*', version)
    .replaceAll('@payloadcms/db-mongodb', '@payloadcms/db-postgres')
  await writeFile(manifestFile, manifest)

  const configFile = path.join(folder, 'src/payload.config.ts')
  const config = (await readFile(configFile, 'utf8'))
    .replace(
      `import { mongooseAdapter } from '@payloadcms/db-mongodb'`,
      `import { postgresAdapter } from '@payloadcms/db-postgres'`,
    )
    .replace(
      /mongooseAdapter\(\{\s*url: process\.env\.DATABASE_URL[^}]*\}\)/,
      'postgresAdapter({ pool: { connectionString: process.env.DATABASE_URL } })',
    )
  if (!config.includes('postgresAdapter({')) throw new Error(`${configFile} looks different`)
  await writeFile(configFile, config)
  await writeFile(
    path.join(folder, 'bunfig.toml'),
    '[install]\nignoreScripts = true\nminimumReleaseAge = 604800\n',
  )
  const lines = Object.entries(settings(databaseURL)).map(([name, value]) => `${name}=${value}\n`)
  await rm(path.join(folder, '.env'), { force: true })
  await appendFile(path.join(folder, '.env'), lines.join(''))

  const run = $.cwd(folder).env(environment(databaseURL) as Record<string, string>)
  await run`bun install`
  await run`node_modules/.bin/payload generate:importmap`
  await run`node_modules/.bin/payload migrate:create initial`
  await run`node_modules/.bin/payload migrate`
  await run`node_modules/.bin/next build`
}
