import path from 'node:path'

import { mcpTools } from './mcp.ts'
import { stripeMethods } from './stripe.ts'

const payloadDir = path.resolve(process.env.PAYLOAD_CHECKOUT ?? `${import.meta.dir}/../../compat/.payload`)
const check = process.argv.includes('--check')

const plugins = {
  redirects: 'plugin-redirects/src/translations/index.ts',
  seo: 'plugin-seo/src/translations/index.ts',
}

const pluginsWithLanguages = {
  ecommerce: 'plugin-ecommerce/src/translations/index.ts',
  'form-builder': 'plugin-form-builder/src/translations/index.ts',
  'import-export': 'plugin-import-export/src/translations/index.ts',
  'multi-tenant': 'plugin-multi-tenant/src/translations/index.ts',
}

const files: Record<string, string> = {
  'LICENSE.md': await Bun.file(`${payloadDir}/LICENSE.md`).text(),
}
for (const [name, source] of Object.entries(plugins)) {
  const { translations } = await import(`${payloadDir}/packages/${source}`)
  files[`${name}.json`] = `${JSON.stringify(translations, null, 2)}\n`
}
for (const [name, source] of Object.entries(pluginsWithLanguages)) {
  const { translations } = await import(`${payloadDir}/packages/${source}`)
  const texts = Object.entries<{ translations: object }>(translations).map(([key, one]) => [key, one.translations])
  files[`${name}.json`] = `${JSON.stringify(Object.fromEntries(texts), null, 2)}\n`
}

files['../src/mcp/tools.json'] = `${JSON.stringify(await mcpTools(payloadDir), null, 2)}\n`
files['../src/stripe/methods.json'] = `${JSON.stringify(await stripeMethods(payloadDir), null, 2)}\n`

const outdated: string[] = []
for (const [name, content] of Object.entries(files)) {
  const file = Bun.file(path.join(import.meta.dir, 'translations', name))
  if ((await file.exists()) && (await file.text()) === content) {
    continue
  }
  outdated.push(name)
  if (!check) {
    await file.write(content)
  }
}

if (check && outdated.length) {
  console.error(`Not the same as in Payload, run bun crates/plugins/update.ts: ${outdated.join(', ')}`)
  process.exit(1)
}
