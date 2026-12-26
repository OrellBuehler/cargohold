import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import module from 'node:module'
import { join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const { entries, files, root } = JSON.parse(readFileSync(process.argv[2], 'utf8'))

const mode = process.env.NODE_ENV || 'development'
for (const name of [`.env.${mode}.local`, '.env.local', `.env.${mode}`, '.env']) {
  const file = join(root, name)
  if (existsSync(file)) {
    process.loadEnvFile(file)
  }
}
const environment = Object.entries(process.env)

const origins = new WeakMap()
const calls = new WeakMap()
const environments = new WeakMap()
const results = new WeakMap()
const given = new WeakMap()
const choices = new Map()
const decisions = new Set()
const loadedFiles = []
const captured = Symbol('captured')
const isGiven = Symbol('given')
const isObject = (value) =>
  (typeof value === 'object' && value !== null) || typeof value === 'function'

globalThis.__cargohold = {
  build(site, args) {
    return Promise.resolve({ [captured]: { args, site } })
  },
  call(site, callee, args) {
    const result = callee(...args)
    const remember = (value) => {
      if (isObject(value) && !origins.has(value) && !calls.has(value)) {
        calls.set(value, { args, name: callee.name, site })
      }
    }
    remember(result)
    if (result instanceof Promise) {
      result.then(remember, () => {})
    }
    return result
  },
  choice(site, test, yes, no) {
    const is = Boolean(test)
    const other = is ? no : yes
    const choice = { is, no: false }
    choices.set(site, choice)
    if (other) {
      try {
        const result = other()
        if (result instanceof Promise) {
          result.catch(() => {})
        }
        choice[is ? 'no' : 'yes'] = result
      } catch {}
    }
    const value = is ? yes() : no ? no() : test
    if (is || no) {
      choice[is ? 'yes' : 'no'] = value
    }
    return value
  },
  decided(site, test) {
    decisions.add(site)
    return test
  },
  file(id, environment) {
    loadedFiles.push([id, environment])
  },
  function(site, value, environment, name) {
    if (!origins.has(value)) {
      origins.set(value, site)
      environments.set(value, environment)
      if (name && !value.name) {
        Object.defineProperty(value, 'name', { configurable: true, value: name })
      }
    }
    return value
  },
  value(site, value, ownMethods) {
    origins.set(value, site)
    for (const [name, [methodSite, environment]] of Object.entries(ownMethods ?? {})) {
      const method = Object.getOwnPropertyDescriptor(value, name)?.value
      if (typeof method === 'function') {
        this.function(methodSite, method, environment, name)
      }
    }
    return value
  },
}

const OFFLINE_MAIL = `
const account = { pass: '', smtp: {}, user: '', web: '' }
const createTestAccount = async () => account
const createTransport = (options) => ({ options, sendMail: async () => ({}), verify: async () => true })
const getTestMessageUrl = () => false
export { createTestAccount, createTransport, getTestMessageUrl }
export default { createTestAccount, createTransport, getTestMessageUrl }
`

const isModule = (url) => {
  const source = url?.startsWith('file:') && files[fileURLToPath(url)]
  return Boolean(source) && !/\b(__dirname|__filename|require\(|module\.exports)/.test(source)
}

module.registerHooks({
  resolve(specifier, context, next) {
    if (specifier === 'nodemailer') {
      const url = `data:text/javascript,${encodeURIComponent(OFFLINE_MAIL)}`
      return { format: 'module', shortCircuit: true, url }
    }
    const found = next(specifier, context)
    return isModule(found.url) ? { ...found, format: 'module' } : found
  },
  load(url, context, next) {
    if (!url.startsWith('file:')) {
      return next(url, context)
    }
    const file = fileURLToPath(url)
    if (/\.(css|scss|sass|less|svg|png|jpe?g|gif|webp|ico|woff2?)$/.test(file)) {
      return { format: 'module', shortCircuit: true, source: 'export default {}' }
    }
    const loaded = next(url, context)
    return file in files ? { ...loaded, source: files[file] } : loaded
  },
})

const findTsx = () => {
  const local = module.createRequire(entries[0])
  try {
    return local('tsx/esm/api')
  } catch {
    return module.createRequire(local.resolve('payload'))('tsx/esm/api')
  }
}
findTsx().register()

const DEFAULT_FEATURES =
  'bold italic underline strikethrough subscript superscript inlineCode paragraph heading align indent unorderedList orderedList checklist link relationship blockquote upload horizontalRule toolbarInline'
const DEFAULT_LINK_FIELDS = 'text linkType url doc newTab'

const give = (kind, properties) => {
  const value = { ...properties, [isGiven]: true }
  given.set(value, { kind, name: properties.key ?? properties.name ?? '' })
  return value
}

const defaults = (kind, key, names) => names.split(' ').map((name) => give(kind, { [key]: name }))

const rootFeatures = () => {
  const feature = new Proxy(give('RootFeature', {}), {
    get(target, key) {
      if (typeof key === 'symbol') {
        return target[key]
      }
      throw new Error(`reads ${key} of a root feature`)
    },
  })
  given.set(feature, { kind: 'RootFeature', name: '' })
  return [feature]
}

const evaluate = (choose, args) => {
  try {
    const value = choose(args)
    if (Array.isArray(value)) {
      results.set(choose, value)
    }
  } catch {}
}

const unreadable = new Proxy(
  {},
  {
    get() {
      throw new Error('reads the config')
    },
  },
)

const isEditor = (value) =>
  typeof value === 'function' && calls.get(value)?.name === 'lexicalEditor'

const isFeature = (value) =>
  typeof value.feature === 'function' && 'serverFeatureProps' in value && 'key' in value

const isLink = (value) =>
  !value[isGiven] &&
  value.key === 'link' &&
  isFeature(value) &&
  typeof value.serverFeatureProps?.fields === 'function'

const nodes = []
const indexes = new Map()

const dump = (value) => {
  if (value === undefined) {
    return { $undefined: true }
  }
  if (value === null || typeof value === 'string' || typeof value === 'boolean') {
    return value
  }
  if (typeof value === 'number') {
    return Number.isFinite(value) ? value : { $number: String(value) }
  }
  if (!isObject(value)) {
    return { $other: String(value) }
  }
  let index = indexes.get(value)
  if (index === undefined) {
    index = nodes.length
    indexes.set(value, index)
    const node = {}
    nodes.push(node)
    try {
      describe(value, node)
    } catch (error) {
      Object.assign(node, { kind: 'other', name: '', text: '' })
      throw error
    }
  }
  return { $: index }
}

const entriesOf = (value) =>
  Object.keys(value).flatMap((key) => {
    try {
      const dumped = dump(value[key])
      return dumped?.$undefined ? [] : [[key, dumped]]
    } catch {
      return []
    }
  })

const describe = (value, node) => {
  if (isEditor(value)) {
    const { args, site } = calls.get(value)
    origins.set(value, site)
    if (typeof args[0]?.features === 'function') {
      evaluate(args[0].features, {
        defaultFeatures: defaults('DefaultFeature', 'key', DEFAULT_FEATURES),
        rootFeatures: rootFeatures(),
      })
    }
  }
  if (isLink(value)) {
    evaluate(value.serverFeatureProps.fields, {
      config: unreadable,
      defaultFields: defaults('DefaultField', 'name', DEFAULT_LINK_FIELDS),
    })
  }
  if (value[isGiven]) {
    const own = given.get(value)
    node.kind = 'other'
    node.name = own?.kind ?? 'Changed'
    node.text = own?.name ?? ''
    return
  }
  if (origins.has(value)) {
    node.site = origins.get(value)
  }
  if (calls.has(value)) {
    const { args, site } = calls.get(value)
    node.call = { args: args.map(dump), site }
  }
  if (typeof value === 'function') {
    if (results.has(value)) {
      node.result = dump(results.get(value))
    }
    node.kind = 'function'
    node.name = value.name
    if (node.site === undefined) {
      node.source = Function.prototype.toString.call(value).slice(0, 4000)
    }
    node.environment = environments.has(value) ? entriesOf(environments.get(value)()) : []
    node.properties = entriesOf(value)
    return
  }
  if (Array.isArray(value)) {
    node.kind = 'array'
    node.items = value.map(dump)
    return
  }
  if (isFeature(value)) {
    const { key, serverFeatureProps } = value
    node.kind = 'object'
    node.properties = [
      ['key', dump(key)],
      ['serverFeatureProps', dump(serverFeatureProps)],
    ]
    return
  }
  const prototype = Object.getPrototypeOf(value)
  if (prototype === null || prototype === Object.prototype) {
    node.kind = 'object'
    node.properties = entriesOf(value)
    return
  }
  node.kind = 'other'
  node.name = value.constructor?.name ?? ''
  if (value instanceof Map || value instanceof Set) {
    node.items = dump([...value])
  }
  node.text =
    value instanceof Date ? value.toISOString() : value instanceof RegExp ? String(value) : ''
}

const isOfficial = (plugin) => plugin.slug?.startsWith('@payloadcms/')

const isChosen = (plugin) =>
  [...choices.values()].some(({ no, yes }) => [no, yes].flat().includes(plugin))

const nameOf = (plugin) => plugin.slug || calls.get(plugin)?.name || plugin.name || 'plugin'

const keepPlaces = (before, after) => {
  for (const kind of ['blocks', 'collections', 'globals']) {
    for (const own of after[kind] ?? []) {
      const original = before[kind]?.find((other) => other.slug === own.slug)
      if (!original || original === own) {
        continue
      }
      for (const known of [origins, calls]) {
        if (known.has(original)) {
          known.set(own, known.get(original))
        } else {
          known.delete(own)
        }
      }
    }
  }
}

const withPlugins = async (original) => {
  if (!Array.isArray(original?.plugins)) {
    return { config: original, plugins: [] }
  }
  const sorted = [...original.plugins].sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
  const kept = sorted.filter(isOfficial)
  let config = original
  const plugins = []
  for (const plugin of sorted.filter((plugin) => !kept.includes(plugin))) {
    if (isChosen(plugin)) {
      kept.push(plugin)
      continue
    }
    const after = sorted.slice(0, sorted.indexOf(plugin)).filter(isOfficial).map(nameOf)
    try {
      const before = { ...config }
      config = await plugin(config)
      keepPlaces(before, config)
      plugins.push({ after, name: nameOf(plugin) })
    } catch (error) {
      kept.push(plugin)
      plugins.push({ error: String(error?.message ?? error), name: nameOf(plugin) })
    }
  }
  if (!plugins.some((plugin) => !plugin.error)) {
    return { config: original, plugins }
  }
  return {
    config: { ...config, plugins: original.plugins.filter((plugin) => kept.includes(plugin)) },
    plugins,
  }
}

const configs = []
for (const entry of entries) {
  try {
    const loaded = await (await import(pathToFileURL(entry).href)).default
    const build = loaded?.[captured]
    if (!build) {
      throw new Error('the file has no default export that comes from buildConfig')
    }
    const { config, plugins } = await withPlugins(build.args[0])
    if (config !== build.args[0]) {
      origins.set(config, origins.get(build.args[0]))
    }
    configs.push({ config: dump(config), entry, plugins })
  } catch (error) {
    configs.push({ entry, error: String(error?.stack ?? error) })
  }
}

const chosen = []
for (const [site, choice] of choices) {
  const [yes, no] = await Promise.allSettled([choice.yes, choice.no])
  chosen.push({ is: choice.is, no: dump(no.value ?? null), site, yes: dump(yes.value ?? null) })
}

const used = nodes.length
const known = loadedFiles.map(([id, environment]) => [id, entriesOf(environment())])
const graph = {
  choices: chosen,
  configs,
  decisions: [...decisions],
  environment,
  files: known,
  nodes,
  used,
}

writeFileSync(process.argv[3], JSON.stringify(graph))
process.exit(0)
