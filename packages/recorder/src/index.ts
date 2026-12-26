import { appendFileSync, mkdirSync } from 'node:fs'
import path from 'node:path'

type Fields = Record<string, unknown>
type Key = number | string

export type RecorderOptions = {
  app?: string
  folder?: string
  limit?: number
}

const FUNCTIONS = new Set([
  'adminThumbnail',
  'baseFilter',
  'baseListFilter',
  'condition',
  'defaultValue',
  'description',
  'externalFileHeaderFilter',
  'filterOptions',
  'formatDocURL',
  'generateEmailHTML',
  'generateEmailSubject',
  'handler',
  'hidden',
  'label',
  'modifyResponseHeaders',
  'plural',
  'preview',
  'singular',
  'slugify',
  'url',
  'validate',
])

const GROUPS = new Set([
  'access',
  'afterChange',
  'afterDelete',
  'afterError',
  'afterForgotPassword',
  'afterLogin',
  'afterLogout',
  'afterMe',
  'afterOperation',
  'afterRead',
  'afterRefresh',
  'beforeChange',
  'beforeDelete',
  'beforeDuplicate',
  'beforeLogin',
  'beforeOperation',
  'beforeRead',
  'beforeValidate',
  'me',
  'refresh',
])

const LEFT_OUT = new Set(['bin', 'db', 'editor', 'email', 'i18n', 'kv', 'plugins', 'sharp'])

const MAX_LENGTH = 200_000

const isPlain = (value: unknown): value is Fields => {
  if (typeof value !== 'object' || value === null) {
    return false
  }
  const prototype = Object.getPrototypeOf(value)
  return prototype === null || prototype === Object.prototype
}

const isRequest = (value: object): value is any => 'payload' in value && ('payloadAPI' in value || 'headers' in value)

const request = (req: any) => ({
  api: req.payloadAPI,
  context: plain(req.context),
  data: plain(req.data),
  fallbackLocale: plain(req.fallbackLocale),
  file: req.file && { mimetype: req.file.mimetype, name: req.file.name, size: req.file.size },
  fileTransform: req.fileTransform ? true : undefined,
  headers: req.headers && Object.fromEntries(req.headers),
  language: req.i18n?.language,
  locale: plain(req.locale),
  method: req.method,
  operation: req.operation,
  query: plain(req.query),
  routeParams: plain(req.routeParams),
  transaction: req.transactionID === undefined ? undefined : String(req.transactionID),
  url: typeof req.url === 'string' ? req.url : undefined,
  user: plain(req.user),
})

const argument = (value: unknown): unknown => {
  if (value === undefined) {
    return { $undefined: true }
  }
  if (!value || typeof value !== 'object') {
    return plain(value)
  }
  if (isRequest(value)) {
    return request(value)
  }
  if (!isPlain(value)) {
    return plain(value)
  }
  const copy: Fields = {}
  for (const [key, item] of Object.entries(value)) {
    const own = item === undefined ? undefined : known(key, item)
    if (own !== undefined) {
      copy[key] = own
    }
  }
  return copy
}

const known = (key: string, value: any): unknown => {
  switch (key) {
    case 'args':
    case 'req':
      return argument(value)
    case 'collection':
    case 'global':
      return typeof value === 'object' && value ? { slug: value.slug } : value
    case 'collectionConfig':
    case 'payload':
    case 'siblingFields':
    case 't':
      return undefined
    case 'i18n':
      return { language: value?.language }
    case 'field':
      return { name: value?.name, type: value?.type }
    default:
      return plain(value)
  }
}

const plain = (value: unknown, seen: unknown[] = []): unknown => {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') {
    return value
  }
  if (typeof value === 'number') {
    return Number.isFinite(value) ? value : { $number: String(value) }
  }
  if (typeof value === 'bigint') {
    return String(value)
  }
  if (typeof value !== 'object' || seen.includes(value)) {
    return undefined
  }
  const inner = [...seen, value]
  if (Array.isArray(value)) {
    return value.map((item) => plain(item, inner) ?? null)
  }
  if (value instanceof Date) {
    return Number.isNaN(value.getTime()) ? null : value.toISOString()
  }
  if (value instanceof Headers) {
    return Object.fromEntries(value)
  }
  if (value instanceof Error) {
    return { message: value.message, name: value.name }
  }
  if ('toHexString' in value && typeof value.toHexString === 'function') {
    return value.toHexString()
  }
  if (!isPlain(value)) {
    return undefined
  }
  const copy: Fields = {}
  for (const key of Object.keys(value)) {
    const item = plain(value[key], inner)
    if (item !== undefined) {
      copy[key] = item
    }
  }
  return copy
}

const response = async (value: Response) => ({
  $response: {
    body: await value.text(),
    headers: Object.fromEntries(value.headers),
    status: value.status,
  },
})

const bodyOf = (name: string, req: any): Promise<string> | undefined =>
  name.endsWith('handler') && req instanceof Request && req.body && !req.bodyUsed
    ? req.clone().text()
    : undefined

const failure = (error: any) => ({
  message: String(error?.message ?? error),
  name: error?.name,
  status: error?.status,
})

export const record = <T extends object>(config: T, options: RecorderOptions = {}): T => {
  const { app = 'app', folder = 'recordings', limit = 100 } = options
  const file = path.resolve(folder, `${app}.jsonl`)
  mkdirSync(path.dirname(file), { recursive: true })
  const written = new Map<string, Set<string>>()

  const write = (entry: Fields & { at: string; function: string }) => {
    const { at, ...call } = entry
    const text = JSON.stringify(call)
    const calls = written.get(entry.function) ?? new Set()
    written.set(entry.function, calls)
    if (calls.size < limit && !calls.has(text) && text.length < MAX_LENGTH) {
      calls.add(text)
      appendFileSync(file, `${JSON.stringify({ ...call, at })}\n`)
    }
  }

  const wrap = (original: Function, name: string) => {
    const recorded = function (this: unknown, ...args: unknown[]) {
      const at = new Date().toISOString()
      const before = args.map(argument)
      const body = bodyOf(name, args[0])
      const save = async (outcome: { error?: unknown; result?: unknown }) => {
        try {
          const after = args.map(argument)
          const isChanged = JSON.stringify(after) !== JSON.stringify(before)
          const { error, result } = outcome
          const call = { args: before, at, function: name, ...(isChanged && { after }) }
          if (error) {
            write({ ...call, error: failure(error), ...(body && { body: await body }) })
          } else if (result instanceof Response) {
            const copy = response(result.clone())
            write({ ...call, result: await copy, ...(body && { body: await body }) })
          } else {
            write({ ...call, result: plain(result) })
          }
        } catch (error) {
          console.error(`A call of ${name} was not recorded: ${error}`)
        }
      }
      let result
      try {
        result = original.apply(this, args)
      } catch (error) {
        void save({ error })
        throw error
      }
      if (typeof result?.then !== 'function') {
        void save({ result })
        return result
      }
      return result.then(
        (value: unknown) => {
          void save({ result: value })
          return value
        },
        (error: unknown) => {
          void save({ error })
          throw error
        },
      )
    }
    const { arguments: _, caller, ...own } = Object.getOwnPropertyDescriptors(original)
    return Object.defineProperties(recorded, own)
  }

  const walk = (value: any, keys: Key[], parents: unknown[]): any => {
    if (typeof value === 'function') {
      const own = keys.filter((key) => typeof key === 'string')
      const key = own.at(-1)
      const isKnown = FUNCTIONS.has(key!) || own.slice(-2).some((name) => GROUPS.has(name))
      return isKnown ? wrap(value, keys.join('.')) : value
    }
    if (parents.includes(value)) {
      return value
    }
    const inner = [...parents, value]
    if (Array.isArray(value)) {
      return value.map((item, index) =>
        walk(item, [...keys, typeof item?.slug === 'string' ? item.slug : index], inner),
      )
    }
    if (!isPlain(value)) {
      return value
    }
    const properties = Object.getOwnPropertyDescriptors(value)
    for (const [key, property] of Object.entries(properties)) {
      if ('value' in property && !(keys.length === 0 && LEFT_OUT.has(key))) {
        property.value = walk(property.value, [...keys, key], inner)
      }
    }
    return Object.defineProperties({}, properties)
  }

  return walk(config, [], [])
}
