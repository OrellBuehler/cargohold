import { realpathSync } from 'node:fs'
import { registerHooks } from 'node:module'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

import { dbAdapters } from '../dbAdapters.ts'
import { exportsOf, parse, sources } from './exports.mjs'

const assets = /\.(css|scss|svg|png|jpe?g|webp|woff2?)$/

const stub = (file) => {
  const names = [...exportsOf(file).keys()]
  const type = parse(file).isClient ? `Symbol.for('react.client.reference')` : 'undefined'
  return [
    `const reference = (name) => Object.defineProperties(`,
    `  () => { throw new Error(name + ' only runs in the browser') },`,
    `  { $$typeof: { value: ${type} }, $$id: { value: ${JSON.stringify(file)} + '#' + name } })`,
    ...names.map((name, index) => `const _${index} = reference(${JSON.stringify(name)})`),
    `export { ${names.map((name, index) => `_${index} as ${name}`).join(', ')} }`,
  ].join('\n')
}

globalThis.clientFiles = new Set()

const browserFiles = new Set()

const renderTable = new URL('./table.ts', import.meta.url).href
const databaseAdapter = new URL('../databaseAdapter.js', import.meta.url).href

const testRunner = 'data:text/javascript,export const expect = { getState: () => ({}) }'

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === 'vitest' && context.parentURL.includes('/__overlay-')) {
      return { shortCircuit: true, url: testRunner }
    }
    if (specifier.endsWith('/renderTable.js') && context.parentURL !== renderTable) {
      return nextResolve(renderTable, context)
    }
    if (specifier.endsWith('/databaseAdapter.js')) {
      return { format: 'module', shortCircuit: true, url: databaseAdapter }
    }
    const resolved = nextResolve(specifier, context)
    if (specifier.startsWith('.') && context.parentURL?.includes('/.panel-import-map-')) {
      browserFiles.add(fileURLToPath(resolved.url.split('?')[0]))
    }
    return resolved
  },
  load(url, context, nextLoad) {
    if (url === databaseAdapter) {
      const { source } = dbAdapters[process.env.PAYLOAD_DATABASE ?? 'mongodb']
      return { format: 'module', shortCircuit: true, source }
    }
    if (!url.startsWith('file:')) {
      return nextLoad(url, context)
    }
    const file = fileURLToPath(url.split('?')[0])
    if (assets.test(file)) {
      const type = file.endsWith('css') ? '' : `/__reference/${path.basename(file)}`
      return { format: 'module', shortCircuit: true, source: `export default ${JSON.stringify(type)}` }
    }
    if (
      sources.test(file) &&
      !file.includes('/node_modules/') &&
      (browserFiles.has(file) || parse(file).isClient)
    ) {
      const real = realpathSync(file)
      globalThis.clientFiles.add(real)
      return { format: 'module', shortCircuit: true, source: stub(real) }
    }
    return nextLoad(url, context)
  },
})
