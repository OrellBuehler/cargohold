import { readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'

const [casesFile, outputFile] = process.argv.slice(2) as [string, string]
process.chdir(path.resolve(import.meta.dirname, '..'))
const { buildConfig } = await import('payload')
const { postgresAdapter } = await import('@payloadcms/db-postgres')
const { initI18n } = await import('../../packages/translations/src/exports/index.ts')
const { validateCollectionData } =
  await import('../../packages/payload/src/utilities/entityInputSchema/validateEntityData.ts')

const cases = JSON.parse(await readFile(casesFile, 'utf8'))
const db = postgresAdapter({ pool: {} })
const config: any = await buildConfig({ ...structuredClone(cases.config), db, secret: 'secret' })
const collections = config.collections.map((config: any) => [config.slug, { config }])
const req: any = {
  i18n: await initI18n({ config: config.i18n, context: 'api', language: 'en' }),
  payload: { collections: Object.fromEntries(collections), config, db: { defaultIDType: 'number' } },
}
for (const one of cases.data) {
  one.errors = null
  try {
    validateCollectionData({ slug: 'posts', data: one.data, partial: one.partial, req })
  } catch (error: any) {
    one.errors = error.data.errors
  }
}
await writeFile(outputFile, `${JSON.stringify(cases, null, 2)}\n`)
process.exit(0)
