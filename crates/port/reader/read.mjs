import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import module from 'node:module'
import { join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { parseEnv, types } from 'node:util'

const { entries, files, root } = JSON.parse(readFileSync(process.argv[2], 'utf8'))

const mode = process.env.NODE_ENV || 'development'
const variables = []
for (const name of [`.env.${mode}.local`, '.env.local', `.env.${mode}`, '.env']) {
  const file = join(root, name)
  if (existsSync(file)) {
    process.loadEnvFile(file)
    variables.push(...Object.keys(parseEnv(readFileSync(file, 'utf8'))))
  }
}
const environment = Object.entries(process.env)

const origins = new WeakMap()
const calls = new WeakMap()
const environments = new WeakMap()
const results = new WeakMap()
const given = new WeakMap()
const changes = new WeakMap()
const defaultFields = new WeakMap()
const classes = new WeakSet()
const modules = new WeakSet()
const choices = new Map()
const decisions = new Set()
const schemas = new Map()
const start = Date.now()
const timers = []
const loadedFiles = []
const captured = Symbol('captured')
const isGiven = Symbol('given')
const isObject = (value) =>
  (typeof value === 'object' && value !== null) || typeof value === 'function'

const { setInterval } = globalThis
globalThis.setInterval = (work, delay, ...args) => {
  if (!origins.has(work)) {
    return setInterval(work, delay, ...args)
  }
  timers.push([work, delay])
  const timer = { hasRef: () => false, ref: () => timer, unref: () => timer }
  return timer
}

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
  class(value, ownStatic, own) {
    classes.add(value)
    this.methods(value, ownStatic)
    this.methods(value.prototype, own)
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
  methods(value, own) {
    for (const [name, [site, environment]] of Object.entries(own)) {
      const method = Object.getOwnPropertyDescriptor(value, name)?.value
      if (typeof method === 'function') {
        this.function(site, method, environment, name)
      }
    }
  },
  module(value) {
    modules.add(value)
    return value
  },
  schema(site, build) {
    try {
      schemas.set(site, build())
    } catch {}
  },
  value(site, value, ownMethods) {
    origins.set(value, site)
    this.methods(value, ownMethods ?? {})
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

const REFINES = /(function _superRefine\((\w+)[^)]*\) \{[^]*?)return ch;/
const KEEPS_REFINES = '$1ch._zod.refines = $2; return ch;'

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
    if (/\/zod\/v4\/core\/api\.c?js$/.test(file) && loaded.source) {
      return { ...loaded, source: String(loaded.source).replace(REFINES, KEEPS_REFINES) }
    }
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

const schemaOf = (value) => {
  const convert = value['~standard']?.jsonSchema?.input
  if (typeof convert !== 'function') {
    return undefined
  }
  const { $schema, ...schema } = convert({ target: 'draft-2020-12' })
  return schema
}

const sqlOf = (chunk) =>
  chunk?.constructor?.name === 'StringChunk'
    ? chunk.value.join('')
    : chunk.queryChunks.map(sqlOf).join('')

const textOf = (value) => {
  if (value instanceof Date) {
    return value.toISOString()
  }
  if (value.constructor?.name === 'SQL') {
    try {
      return sqlOf(value)
    } catch {
      return ''
    }
  }
  return value instanceof RegExp ? String(value) : String(value.uriTemplate ?? '')
}

const isZod = (value) => Boolean(value._zod?.def ?? value._def?.typeName)

const HOUR = 3_600_000

const inAnHour = (work) => {
  const { Date: Own } = globalThis
  globalThis.Date = class extends Own {
    constructor(...args) {
      super(...(args.length > 0 ? args : [Own.now() + HOUR]))
    }
    static now() {
      return Own.now() + HOUR
    }
  }
  try {
    return work()
  } finally {
    globalThis.Date = Own
  }
}

const fixed = (read) => {
  const value = read()
  if (value === undefined) {
    return { missing: true }
  }
  return JSON.stringify(value) === JSON.stringify(inAnHour(read)) ? { value } : { changes: true }
}

const messageOf = ({ error }) => {
  if (typeof error !== 'function') {
    return {}
  }
  return { message: origins.has(error) ? error : (error({}) ?? { changes: true }) }
}

const CHANGES = [
  ['trim', 'aB'],
  ['to_lower_case', ' ab '],
  ['to_upper_case', ' AB '],
]

const checkOf = (check) => {
  const { def } = check._zod
  const own = { rule: def.check, aborts: Boolean(def.abort), ...messageOf(def) }
  switch (def.check) {
    case 'custom':
      return {
        ...own,
        params: def.params,
        path: def.path,
        pushes: origins.has(check._zod.check) ? check._zod.check : undefined,
        refines: check._zod.refines,
        test: def.fn,
        when: def.when,
      }
    case 'describe':
    case 'meta':
      return []
    case 'greater_than':
    case 'less_than':
      if (def.value instanceof Date) {
        const limit = def.value.getTime()
        return { ...own, includes: def.inclusive, limit, changes: limit >= start - HOUR }
      }
      return { ...own, includes: def.inclusive, limit: def.value }
    case 'length_equals':
      return { ...own, limit: def.length }
    case 'max_length':
      return { ...own, limit: def.maximum }
    case 'min_length':
      return { ...own, limit: def.minimum }
    case 'multiple_of':
      return { ...own, limit: def.value }
    case 'number_format':
      return { ...own, format: def.format }
    case 'overwrite': {
      const text = origins.has(def.tx) ? undefined : def.tx(' aB ')
      return { ...own, change: CHANGES.find(([, changed]) => changed === text)?.[0] }
    }
    case 'string_format':
      return {
        ...own,
        format: def.format,
        hostname: def.hostname,
        normalizes: def.normalize,
        part: def.position === undefined ? (def.prefix ?? def.suffix ?? def.includes) : undefined,
        pattern: def.pattern,
        protocol: def.protocol,
        test: def.fn,
      }
    default:
      return own
  }
}

const REFUSED = ['Codec', 'ExactOptional', 'InstanceOf', 'Xor']

const open = []

const zodOf = (schema) => {
  const { def, traits } = schema._zod ?? {}
  if (!def) {
    return { form: 'zod 3' }
  }
  const refused = REFUSED.find((name) => traits.has(`$Zod${name}`) || traits.has(`Zod${name}`))
  if (refused) {
    return { form: refused }
  }
  if (open.includes(schema)) {
    return { form: 'recursive', to: schema }
  }
  open.push(schema)
  const checks = traits.has('$ZodCheck') ? [schema, ...(def.checks ?? [])] : (def.checks ?? [])
  const own = { form: def.type, checks: checks.flatMap(checkOf), ...messageOf(def) }
  if (def.coerce) {
    own.coerced = true
  }
  switch (def.type) {
    case 'array':
      own.item = zodOf(def.element)
      break
    case 'catch':
      own.inner = zodOf(def.innerType)
      own.other = origins.has(def.catchValue) ? { changes: true } : fixed(() => def.catchValue({}))
      break
    case 'default':
    case 'prefault':
      own.inner = zodOf(def.innerType)
      own.other = fixed(() => def.defaultValue)
      break
    case 'enum':
      own.values = [...schema._zod.values]
      break
    case 'intersection':
      own.left = zodOf(def.left)
      own.right = zodOf(def.right)
      break
    case 'literal':
      own.values = def.values
      break
    case 'lazy':
      own.inner = zodOf(def.getter())
      break
    case 'nonoptional':
    case 'nullable':
    case 'optional':
    case 'readonly':
      own.inner = zodOf(def.innerType)
      break
    case 'object':
      own.others = def.catchall && zodOf(def.catchall)
      own.parts = Object.entries(def.shape).map(([key, part]) => [key, zodOf(part)])
      break
    case 'pipe':
      own.inner = zodOf(def.in)
      own.next = zodOf(def.out)
      break
    case 'record':
      own.key = zodOf(def.keyType)
      own.partial = Boolean(def.partial)
      own.value = zodOf(def.valueType)
      own.mode = def.mode
      break
    case 'transform':
      own.change = def.transform
      break
    case 'tuple':
      own.items = def.items.map(zodOf)
      own.rest = def.rest && zodOf(def.rest)
      break
    case 'union':
      own.discriminator = def.discriminator
      own.fallback = def.unionFallback
      own.options = def.options.map(zodOf)
      break
  }
  open.pop()
  return own
}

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
    return { [typeof value === 'bigint' ? '$bigint' : '$other']: String(value) }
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

const entriesOf = (value, keepsUndefined = false) =>
  Object.keys(value).flatMap((key) => {
    try {
      const dumped = dump(value[key])
      return dumped?.$undefined && !keepsUndefined ? [] : [[key, dumped]]
    } catch {
      return []
    }
  })

const methodsOf = (value) => {
  const names = new Set()
  let owner = value
  while (owner && owner !== Object.prototype && owner !== Function.prototype) {
    for (const name of Object.getOwnPropertyNames(owner)) {
      const method = Object.getOwnPropertyDescriptor(owner, name).value
      if (typeof method === 'function' && origins.has(method)) {
        names.add(name)
      }
    }
    owner = Object.getPrototypeOf(owner)
  }
  const own = Object.keys(value)
  return [...names]
    .filter((name) => !own.includes(name))
    .map((name) => [name, dump(value[name])])
}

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
  if (changes.has(value)) {
    node.changes = dump(changes.get(value))
  }
  if (defaultFields.has(value)) {
    node.place = defaultFields.get(value)
  }
  if (modules.has(value)) {
    node.kind = 'object'
    node.properties = entriesOf(value)
    return
  }
  if (types.isModuleNamespaceObject(value)) {
    Object.assign(node, { kind: 'other', name: 'Module', text: '' })
    return
  }
  if (isZod(value)) {
    try {
      node.schema = dump(zodOf(value))
    } catch {
      open.length = 0
    }
  }
  try {
    const schema = schemaOf(value)
    if (schema) {
      node.kind = 'object'
      node.properties = entriesOf(schema)
      return
    }
  } catch (error) {
    if (!node.schema) {
      throw error
    }
    Object.assign(node, { kind: 'other', name: 'Schema', text: String(error) })
    return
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
    node.environment = environments.has(value) ? entriesOf(environments.get(value)(), true) : []
    node.properties = entriesOf(value)
    if (classes.has(value)) {
      node.properties.push(...methodsOf(value))
    }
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
  if (classes.has(prototype.constructor)) {
    node.kind = 'object'
    node.properties = [...entriesOf(value), ...methodsOf(value)]
    return
  }
  node.kind = 'other'
  node.name = value.constructor?.name ?? ''
  if (value instanceof Map || value instanceof Set) {
    node.items = dump([...value])
  }
  node.text = textOf(value)
}

const isPlain = (value) =>
  isObject(value) && [Object.prototype, null].includes(Object.getPrototypeOf(value))

const isSame = (first, second, depth = 0) => {
  if (first === second || depth > 20) {
    return first === second
  }
  const areSame = (keys) => keys.every((key) => isSame(first[key], second[key], depth + 1))
  if (Array.isArray(first) && Array.isArray(second)) {
    return first.length === second.length && areSame([...first.keys()])
  }
  return (
    isPlain(first) &&
    isPlain(second) &&
    areSame([...new Set([...Object.keys(first), ...Object.keys(second)])])
  )
}

const startsWith = (list, start) =>
  Array.isArray(list) &&
  Array.isArray(start) &&
  start.every((item, at) => isSame(item, list[at]))

const PARTS = ['access', 'admin', 'hooks', 'upload']

const copyWith = (value, entries) => {
  const copy = Object.fromEntries(entries)
  if (origins.has(value)) {
    origins.set(copy, origins.get(value))
  }
  return copy
}

const changesOf = (before, after) => {
  const change = { dropped: [], extended: [] }
  const set = {}
  const fields = ['fields', 'tabs'].find((key) => Array.isArray(before[key] ?? after[key]))
  for (const key of new Set([...Object.keys(before), ...Object.keys(after)])) {
    const [old, own] = [before[key], after[key]]
    if (key === fields || isSame(old, own)) {
      continue
    }
    if (own === undefined || own === null) {
      change.dropped.push(key)
    } else if (PARTS.includes(key) && isPlain(old) && isPlain(own)) {
      const isKept = (part) => key !== 'hooks' || startsWith(own[part], old[part])
      const lost = Object.keys(old).filter((part) => own[part] === undefined || !isKept(part))
      if (['admin', 'upload'].includes(key) && lost.length > 0) {
        set[key] = own
        continue
      }
      change.extended.push(key)
      change.dropped.push(...lost.map((part) => `${key}.${part}`))
      set[key] = copyWith(
        own,
        Object.entries(own)
          .filter(([part, value]) => !isSame(old[part], value))
          .map(([part, value]) => {
            const isLonger = key === 'hooks' && old[part] && isKept(part)
            return [part, isLonger ? value.slice(old[part].length) : value]
          }),
      )
    } else if (key === 'blocks' && startsWith(own, old)) {
      set.blocks = own.slice(old.length)
    } else {
      set[key] = own
    }
  }
  change.set = copyWith(after, Object.entries(set))
  return fields
    ? { ...change, ...changesIn(before[fields] ?? [], after[fields] ?? []), fields }
    : change
}

const holdsDefaults = (value, depth = 0) => {
  if (!isObject(value) || depth > 20) {
    return false
  }
  if (defaultFields.has(value)) {
    return true
  }
  const inner = Array.isArray(value) ? value : isPlain(value) ? Object.values(value) : []
  return inner.some((item) => holdsDefaults(item, depth + 1))
}

const changesIn = (before, after) => {
  const pairs = after.map((field) => before.find((old) => isSame(old, field)))
  after.forEach((field, at) => {
    pairs[at] ??= before.find(
      (old) => !pairs.includes(old) && old.name === field?.name && old.type === field?.type,
    )
  })
  const places = pairs.filter(Boolean).map((old) => before.indexOf(old))
  const change = {
    added: [],
    changed: [],
    isInside: !pairs.some(Boolean) && holdsDefaults(after),
    isMoved: places.some((place, at) => place <= (places[at - 1] ?? -1)),
    removed: before.filter((old) => !pairs.includes(old)).map(({ name }) => name ?? null),
  }
  after.forEach((field, at) => {
    const old = pairs[at]
    if (!old) {
      const isLast = !pairs.slice(at).some(Boolean)
      change.added.push({ at: isLast ? null : at, field })
    } else if (!isSame(old, field)) {
      const { name = null, type = 'tab' } = field
      change.changed.push({ ...changesOf(old, field), name, type })
    }
  })
  return change
}

const FORM_BUILDER = '@payloadcms/plugin-form-builder'
const OVERRIDES = {
  [FORM_BUILDER]: ['formOverrides', 'formSubmissionOverrides'],
  '@payloadcms/plugin-redirects': ['overrides'],
  '@payloadcms/plugin-search': ['searchOverrides'],
}
const COLLECTION_CHANGE = /^override(Export|Import)?Collection$|CollectionOverride$/
const WHOLE_CHANGES = ['@payloadcms/plugin-ecommerce', '@payloadcms/plugin-import-export']
const FORM_FIELDS =
  'checkbox country email message number payment select state text textarea upload'.split(' ')

const deepCopy = (value, depth = 0) => {
  if (depth > 20) {
    return value
  }
  if (Array.isArray(value)) {
    return value.map((item) => deepCopy(item, depth + 1))
  }
  return isPlain(value)
    ? Object.fromEntries(Object.entries(value).map(([key, item]) => [key, deepCopy(item, depth + 1)]))
    : value
}

const runWith = async (plugin, options, config) => {
  const own = plugin.options
  plugin.options = options
  try {
    await plugin(deepCopy(config))
  } catch {
  } finally {
    plugin.options = own
  }
}

const watchedChange = (choose) => (args) => {
  const collection = args.defaultJobsCollection ?? args.defaultCollection ?? args.collection
  const fields = args.defaultFields ?? collection.fields ?? []
  const before = deepCopy(collection ?? fields)
  fields.forEach((field, at) => defaultFields.set(field, [at, fields.length]))
  const keep = (own) => {
    const change = collection ? changesOf(before, own) : changesIn(before, own)
    const isClear = !changes.has(choose) || isSame(changes.get(choose), change)
    changes.set(choose, isClear ? change : null)
    return own
  }
  const own = choose(args)
  return own instanceof Promise ? own.then(keep) : keep(own)
}

const withWatched = (value, key = '') => {
  if (typeof value === 'function') {
    return key === 'addressFields' || COLLECTION_CHANGE.test(key) ? watchedChange(value) : value
  }
  if (Array.isArray(value)) {
    return value.map((item) => withWatched(item))
  }
  return isPlain(value)
    ? Object.fromEntries(Object.entries(value).map(([name, item]) => [name, withWatched(item, name)]))
    : value
}

const watched = (holder) => {
  const choose = holder?.fields
  if (typeof choose !== 'function') {
    return holder
  }
  return {
    ...holder,
    fields: (args) => {
      const own = choose(args)
      if (Array.isArray(own)) {
        changes.set(choose, changesIn(args.defaultFields, own))
      }
      return own
    },
  }
}

const formBlock = async (plugin, name, value, config) => {
  let block
  const off = Object.fromEntries(FORM_FIELDS.map((field) => [field, false]))
  const formOverrides = {
    fields: ({ defaultFields }) => {
      block = defaultFields.find((field) => field.name === 'fields')?.blocks[0]
      return defaultFields
    },
  }
  const fields = { ...off, [name]: value }
  await runWith(plugin, { ...plugin.options, fields, formOverrides }, config)
  return block
}

const compareWithDefaults = async (plugin, config) => {
  if (!isPlain(plugin.options)) {
    return
  }
  if (WHOLE_CHANGES.includes(plugin.slug)) {
    await runWith(plugin, withWatched(plugin.options), config)
    return
  }
  const parts = [plugin.options, ...(OVERRIDES[plugin.slug] ?? []).map((name) => plugin.options[name])]
  if (parts.some((part) => typeof part?.fields === 'function')) {
    const options = { ...watched(plugin.options) }
    for (const name of OVERRIDES[plugin.slug] ?? []) {
      options[name] = watched(options[name])
    }
    await runWith(plugin, options, config)
  }
  if (plugin.slug !== FORM_BUILDER) {
    return
  }
  for (const [name, value] of Object.entries(plugin.options.fields ?? {})) {
    if (isPlain(value) && name !== 'payment') {
      const before = await formBlock(plugin, name, true, config)
      if (before) {
        changes.set(value, changesOf(before, await formBlock(plugin, name, value, config)))
      }
    }
  }
}

const JOB_FIELDS = {
  input: 'json',
  completedAt: 'date',
  totalTried: 'number',
  hasError: 'checkbox',
  error: 'json',
  log: 'array',
  workflowSlug: 'select',
  taskSlug: 'select',
  queue: 'text',
  waitUntil: 'date',
  processingUntil: 'date',
  processingToken: 'text',
  concurrencyKey: 'text',
}

const compareJobsCollection = async (choose) => {
  const defaultJobsCollection = {
    slug: 'payload-jobs',
    admin: { group: 'System', hidden: true },
    endpoints: [],
    fields: Object.entries(JOB_FIELDS).map(([name, type]) => ({ name, type })),
    hooks: {},
    lockDocuments: false,
    versions: false,
  }
  try {
    await watchedChange(choose)({ defaultJobsCollection })
  } catch {}
}

const isOfficial = (plugin) => plugin.slug?.startsWith('@payloadcms/')

const changedAfter = new Map()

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

const addedBy = async (plugin, config) => {
  const copy = deepCopy({ collections: config.collections ?? [], globals: config.globals ?? [] })
  const known = copy.collections.map(({ slug }) => slug)
  try {
    const made = await plugin({ ...deepCopy(config), ...copy })
    const others = made.collections.filter(({ slug }) => known.includes(slug))
    return {
      added: made.collections.filter(({ slug }) => !known.includes(slug)),
      isApart: isSame(others, config.collections ?? []) && isSame(made.globals, config.globals ?? []),
    }
  } catch {
    return { added: [], isApart: false }
  }
}

const changedBy = (plugin, before, after) => {
  const changedCollections = before.flatMap((old) => {
    const own = after.find(({ slug }) => slug === old.slug)
    const change = own && changesOf(old, own)
    return own && isSame(old, own) ? [] : [{ slug: old.slug, change }]
  })
  if (changedCollections.length > 0) {
    changedAfter.set(plugin, Object.assign(() => {}, { changedCollections, order: plugin.order, plugin }))
  }
}

const withPlugins = async (original) => {
  if (!Array.isArray(original?.plugins)) {
    return { config: original, plugins: [] }
  }
  const sorted = [...original.plugins].sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
  const kept = sorted.filter((plugin) => isOfficial(plugin) || isChosen(plugin))
  const last = sorted.findLastIndex((plugin) => !kept.includes(plugin))
  let config = original
  let added = []
  const whole = () => ({ ...config, collections: [...(config.collections ?? []), ...added] })
  const after = []
  const plugins = []
  for (const plugin of sorted.slice(0, last + 1)) {
    if (kept.includes(plugin)) {
      if (isOfficial(plugin)) {
        const own = await addedBy(plugin, whole())
        added.push(...own.added)
        if (!own.isApart) {
          after.push(nameOf(plugin))
        }
      }
      continue
    }
    try {
      const before = { ...config }
      const [own, old] = [added, deepCopy(added)]
      for (const { fields } of own) {
        fields.forEach((field, at) => defaultFields.set(field, [at, fields.length]))
      }
      const isOwn = ({ slug }) => own.some((other) => other.slug === slug)
      const made = await plugin(own.length > 0 ? whole() : config)
      added = made.collections?.filter(isOwn) ?? []
      changedBy(plugin, old, added)
      config =
        own.length > 0
          ? { ...made, collections: made.collections?.filter((collection) => !isOwn(collection)) }
          : made
      keepPlaces(before, config)
      plugins.push({ after: [...after], name: nameOf(plugin) })
    } catch (error) {
      kept.push(plugin)
      plugins.push({ error: String(error?.message ?? error), name: nameOf(plugin) })
    }
  }
  if (!plugins.some((plugin) => !plugin.error)) {
    return { config: original, plugins }
  }
  return {
    config: {
      ...config,
      plugins: original.plugins
        .map((plugin) => (kept.includes(plugin) ? plugin : changedAfter.get(plugin)))
        .filter(Boolean),
    },
    plugins,
  }
}

const startedTimers = () =>
  timers.splice(0).map(([work, delay]) => ({ delay: Number(delay) || 1, work: dump(work) }))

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
    const own = isPlain(config?.config) ? config.config : config
    for (const plugin of (own?.plugins ?? []).filter(isOfficial)) {
      await compareWithDefaults(plugin, own)
    }
    if (typeof own?.jobs?.jobsCollectionOverrides === 'function') {
      await compareJobsCollection(own.jobs.jobsCollectionOverrides)
    }
    configs.push({ config: dump(config), entry, plugins, timers: startedTimers() })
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
const inline = [...schemas]
  .filter(([, schema]) => isObject(schema) && isZod(schema))
  .map(([site, schema]) => [site, dump(schema)])
const known = loadedFiles.map(([id, environment]) => [id, entriesOf(environment())])
const graph = {
  choices: chosen,
  configs,
  decisions: [...decisions],
  environment,
  files: known,
  nodes,
  schemas: inline,
  used,
  variables,
}

writeFileSync(process.argv[3], JSON.stringify(graph))
process.exit(0)
