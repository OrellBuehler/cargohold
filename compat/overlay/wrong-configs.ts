import { readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'

const [casesFile, outputFile] = process.argv.slice(2) as [string, string]
process.chdir(path.resolve(import.meta.dirname, '..'))
const { buildConfig } = await import('payload')
const { postgresAdapter } = await import('@payloadcms/db-postgres')

const cases = JSON.parse(await readFile(casesFile, 'utf8'))
for (const one of cases) {
  try {
    const db = postgresAdapter({ pool: {} })
    await buildConfig({ ...structuredClone(one.config), db, secret: 'secret' })
    one.error = null
  } catch (error: any) {
    one.error = { message: error.message, name: error.name.replace('APIError', 'Error') }
  }
}
await writeFile(outputFile, `${JSON.stringify(cases, null, 2)}\n`)
process.exit(0)
