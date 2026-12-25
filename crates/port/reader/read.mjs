import { readFileSync, writeFileSync } from 'node:fs'
import module from 'node:module'
import { fileURLToPath, pathToFileURL } from 'node:url'

const { entries, files } = JSON.parse(readFileSync(process.argv[2], 'utf8'))

const origins = new WeakMap()
const calls = new WeakMap()
const environments = new WeakMap()
const methods = new WeakMap()
const captured = Symbol('captured')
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
        calls.set(value, { args, site })
      }
    }
    remember(result)
    if (result instanceof Promise) {
      result.then(remember, () => {})
    }
    return result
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
    if (ownMethods) {
      methods.set(value, ownMethods)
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

module.registerHooks({
  resolve(specifier, context, next) {
    if (specifier === 'nodemailer') {
      const url = `data:text/javascript,${encodeURIComponent(OFFLINE_MAIL)}`
      return { format: 'module', shortCircuit: true, url }
    }
    return next(specifier, context)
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
    describe(value, node)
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
  if (origins.has(value)) {
    node.site = origins.get(value)
  }
  if (calls.has(value)) {
    const { args, site } = calls.get(value)
    node.call = { args: args.map(dump), site }
  }
  if (typeof value === 'function') {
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
  const prototype = Object.getPrototypeOf(value)
  if (prototype === null || prototype === Object.prototype) {
    const own = methods.get(value)
    for (const [name, [site, environment]] of Object.entries(own ?? {})) {
      if (typeof value[name] === 'function') {
        globalThis.__cargohold.function(site, value[name], environment, name)
      }
    }
    node.kind = 'object'
    node.properties = entriesOf(value)
    return
  }
  node.kind = 'other'
  node.name = value.constructor?.name ?? ''
  node.text =
    value instanceof Date ? value.toISOString() : value instanceof RegExp ? String(value) : ''
}

const configs = []
for (const entry of entries) {
  try {
    const loaded = await (await import(pathToFileURL(entry).href)).default
    const build = loaded?.[captured]
    if (!build) {
      throw new Error('the file has no default export that comes from buildConfig')
    }
    configs.push({ config: dump(build.args[0]), entry })
  } catch (error) {
    configs.push({ entry, error: String(error?.stack ?? error) })
  }
}

writeFileSync(process.argv[3], JSON.stringify({ configs, nodes }))
process.exit(0)
