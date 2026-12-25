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

const isShown = ({ admin, name }: any) => name !== '_components' || Object.values(admin.components).some(Boolean)

const describeEditors = (config: any) => {
  const editors: Record<string, unknown> = {}
  const walk = (fields: any[] = [], path: string, depth = 0) => {
    for (const field of fields) {
      const own = field.name ? `${path}.${field.name}` : path
      if (field.type === 'richText') {
        describe(field.editor, own, depth)
      }
      for (const block of field.blocks ?? []) {
        walk(block.fields, `${own}.${block.slug}`, depth)
      }
      walk(field.tabs ?? field.fields, own, depth)
    }
  }
  const describe = (editor: any, path: string, depth = 0) => {
    if (!editor?.editorConfig || depth >= 3) {
      return
    }
    const { admin, views } = editor.FieldComponent.serverProps
    const { lexical, resolvedFeatureMap } = editor.editorConfig
    const features: any[] = [...resolvedFeatureMap.values()]
    const schemas = features.flatMap((feature: any) => {
      const props = feature.sanitizedServerFeatureProps
      const own = feature.generateSchemaMap?.({ config, i18n: {}, props, schemaMap: new Map(), schemaPath: '' })
      return [...(own ?? [])]
        .filter(([, schema]: any) => 'fields' in schema)
        .map(([name, schema]: any) => [`${feature.key}.${name}`, schema.fields.filter(isShown)])
    })
    editors[path] = toData(
      {
        admin,
        config: lexical?.namespace === 'lexical' ? undefined : lexical,
        features: features.map((feature: any) => ({
          slug: feature.key,
          client: feature.ClientFeature,
          imports: Array.isArray(feature.componentImports) ? undefined : feature.componentImports,
          props: feature.clientFeatureProps,
        })),
        fields: Object.fromEntries(schemas),
        views,
      },
      '',
      [],
    )
    schemas.forEach(([name, fields]: any) => walk(fields, `${path}.${name}`, depth + 1))
  }
  describe(config.editor, 'editor')
  for (const [kind, list] of Object.entries({ blocks: config.blocks, collections: config.collections, globals: config.globals })) {
    ;(list as any[] | undefined)?.forEach((one) => walk(one.fields, `${kind}.${one.slug}`))
  }
  return editors
}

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
snapshots.editors = describeEditors(config)

const graphqlPackage = path.resolve('../packages/graphql/package.json')
const { configToSchema } = await import('../../packages/graphql/src/index.ts')
const { printSchema } = module.createRequire(graphqlPackage)('graphql')
try {
  snapshots.schema = printSchema(configToSchema(config).schema)
} catch (error) {
  snapshots.schemaError = String(error)
}

process.chdir(path.resolve(import.meta.dirname, '../..'))
const { initI18n } = await import('../../packages/translations/src/exports/index.ts')
const { getCollectionInputSchema, getGlobalInputSchema } =
  await import('../../packages/payload/src/utilities/entityInputSchema/getEntityInputSchema.ts')
const { generateTypes } = await import('../../packages/payload/src/cli/commands/generateTypes.ts')

const editors: unknown[] = []
let depth = 0
const watched = new Set<any>()

const watchEditor = (editor: any) => {
  if (watched.has(editor) || typeof editor.jsonSchema !== 'function') {
    return
  }
  watched.add(editor)
  const { jsonSchema } = editor
  editor.jsonSchema = (args: any) => {
    const before = new Map([...args.interfaceNameDefinitions].map(([key, one]) => [key, JSON.stringify(one)]))
    depth += 1
    const schema = jsonSchema(args)
    depth -= 1
    if (depth) {
      return schema
    }
    const definitions = [...args.interfaceNameDefinitions].filter(
      ([key, one]) => before.get(key) !== JSON.stringify(one),
    )
    editors.push({
      definitions,
      field: args.field.name,
      schema,
      types: [...args.typeStringDefinitions],
    })
    return schema
  }
}

const visit = (value: any, seen: Set<unknown>) => {
  if (typeof value !== 'object' || value === null || seen.has(value)) {
    return
  }
  seen.add(value)
  if (value.type === 'richText' && value.editor) {
    watchEditor(value.editor)
  }
  Object.values(value).forEach((one) => visit(one, seen))
}

const types = async () => {
  const seen = new Set<unknown>()
  ;[config.blocks, config.collections, config.globals, config.jobs, config.admin.dashboard].forEach((one) =>
    visit(one, seen),
  )
  const { types: text } = await generateTypes(config, { log: false, returnString: true })
  const { collections, db, globals } = config
  const configs = collections.map((config: any) => [config.slug, { config }])
  const req: any = {
    i18n: await initI18n({ config: config.i18n, context: 'api', language: 'en' }),
    payload: { collections: Object.fromEntries(configs), config, db },
  }
  const purposes = ['discovery', 'validation'] as const
  const inputs = [
    ...collections.map(({ slug }: any) =>
      purposes.map((schemaPurpose) => getCollectionInputSchema({ collectionSlug: slug, req, schemaPurpose })),
    ),
    ...globals.map(({ slug }: any) =>
      purposes.map((schemaPurpose) => getGlobalInputSchema({ globalSlug: slug, req, schemaPurpose })),
    ),
  ]
  return { editors, inputs, text }
}

const generated = await types().catch((error: Error) => ({ error: error.message }))

await mkdir(path.dirname(outputFile), { recursive: true })
await writeFile(outputFile, JSON.stringify({ ...snapshots, types: generated }))
process.exit(0)
