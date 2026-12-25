import { mkdir, rename, writeFile } from 'node:fs/promises'
import module from 'node:module'
import path from 'node:path'
import { pathToFileURL } from 'node:url'

const [configFile, outputFile] = process.argv.slice(2) as [string, string]

const isEditor = (value: any) =>
  'CellComponent' in value || ('FieldComponent' in value && 'validate' in value)

const toData = (value: any, key: string, parents: any[]): unknown => {
  switch (typeof value) {
    case 'bigint':
      return String(value)
    case 'function':
      return Object.keys(value).length
        ? { $function: true, ...entries(value, parents) }
        : { $function: true }
    case 'number':
      return Number.isFinite(value) ? value : { $number: String(value) }
    case 'object':
      break
    case 'symbol':
      return undefined
    default:
      return value
  }
  if (value === null) {
    return null
  }
  if (parents.includes(value)) {
    return { $circular: true }
  }
  if (value instanceof Date) {
    return { $date: value.toISOString() }
  }
  if (value instanceof RegExp) {
    return { $regexp: String(value) }
  }
  if (Array.isArray(value)) {
    return value.map((item) => toData(item, key, [...parents, value]) ?? null)
  }
  if (value instanceof Map) {
    return toData([...value], key, [...parents, value])
  }
  if (value instanceof Set) {
    return toData([...value], key, [...parents, value])
  }
  if (key === 'editor' && isEditor(value)) {
    return { $adapter: 'lexical' }
  }
  if (typeof value.dateFNSKey === 'string') {
    return { dateFNSKey: value.dateFNSKey, translations: {} }
  }
  return entries(value, parents)
}

const entries = (value: any, parents: any[]) =>
  Object.fromEntries(
    Object.keys(value)
      .map((key) => [key, toData(value[key], key, [...parents, value])])
      .filter(([, item]) => item !== undefined),
  )

const snapshots: Record<string, unknown> = {}

;(globalThis as any).__cargoholdSnapshot = (name: string, config: unknown) => {
  snapshots[name] = toData(config, '', [])
}

module.registerHooks({
  load(url, context, nextLoad) {
    const loaded = nextLoad(url, context)
    if (!/\/packages\/payload\/(src|dist)\/config\/build\.[jt]s/.test(url)) {
      return loaded
    }
    const source = String(loaded.source)
      .replace(/(async function buildConfig\(config[^)]*\)[^{]*\{)/, "$1 __cargoholdSnapshot('original', config);")
      .replace(/return sanitizeConfig\(config\)/, "__cargoholdSnapshot('input', config); return sanitizeConfig(config)")
    if (source.split('__cargoholdSnapshot').length !== 3) {
      throw new Error(`buildConfig of Payload changed, ${url} needs new hooks`)
    }
    return { ...loaded, source }
  },
})

process.chdir(path.resolve(import.meta.dirname, '..'))
const { dbAdapters } = await import('../dbAdapters.ts')
const adapterFile = path.resolve('databaseAdapter.js')
await writeFile(`${adapterFile}.${process.pid}`, dbAdapters.postgres.source)
await rename(`${adapterFile}.${process.pid}`, adapterFile)
const loaded = await import(pathToFileURL(path.resolve(configFile)).href)
const config = await loaded.default
if (!snapshots.input) {
  process.exit(4)
}
;(globalThis as any).__cargoholdSnapshot('finished', config)

const graphqlPackage = path.resolve('../packages/graphql/package.json')
const { configToSchema } = await import('../../packages/graphql/src/index.ts')
const { printSchema } = module.createRequire(graphqlPackage)('graphql')
try {
  snapshots.schema = printSchema(configToSchema(config).schema)
} catch (error) {
  snapshots.schemaError = String(error)
}

await mkdir(path.dirname(outputFile), { recursive: true })
await writeFile(outputFile, JSON.stringify(snapshots))
process.exit(0)
