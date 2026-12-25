import { $ } from 'bun'
import path from 'node:path'

const payloadDir = path.resolve(process.env.PAYLOAD_CHECKOUT ?? `${import.meta.dir}/../../compat/.payload`)
const languagesDir = path.join(import.meta.dir, 'languages')
const check = process.argv.includes('--check')

const { translations } = await import(`${payloadDir}/packages/translations/src/exports/all.ts`)

const files = new Map<string, string>(
  Object.entries(translations).map(([code, language]) => [
    `${code}.json`,
    `${JSON.stringify(language, null, 2)}\n`,
  ]),
)
files.set('LICENSE.md', await Bun.file(`${payloadDir}/LICENSE.md`).text())

const existing = await Array.fromAsync(new Bun.Glob('*').scan(languagesDir))
const outdated = existing.filter((name) => !files.has(name))

for (const [name, content] of files) {
  const file = Bun.file(path.join(languagesDir, name))
  if ((await file.exists()) && (await file.text()) === content) {
    continue
  }
  outdated.push(name)
  if (!check) {
    await file.write(content)
  }
}

if (check && outdated.length) {
  console.error(`Not the same as in Payload, run bun crates/translations/update.ts: ${outdated.join(', ')}`)
  process.exit(1)
}
if (!check) {
  for (const name of existing.filter((name) => !files.has(name))) {
    await $`rm ${path.join(languagesDir, name)}`
  }
}
