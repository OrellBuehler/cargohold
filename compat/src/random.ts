import { $ } from 'bun'
import { cp, mkdir, rm, symlink } from 'node:fs/promises'
import path from 'node:path'

import { compatDir, payloadDir, resultsDir } from './checkout.ts'
import { copySQLite, createDatabase } from './database.ts'
import { askGraphQL, type Part, print, type Schema, schemaQuery, type SchemaType, shapesOf, smaller as smallerParts, withoutOrder } from './graphql.ts'
import { type Answer, Server } from './server.ts'

type Block = { fields?: Field[]; slug: string }

export type Field = {
  blockReferences?: Block[]
  blocks?: Block[]
  fields?: Field[]
  hasMany?: boolean
  localized?: boolean
  name?: string
  options?: (string | { value: string })[]
  relationTo?: string | string[]
  tabs?: Field[]
  type: string
}

export type Collection = {
  auth?: unknown
  fields?: Field[]
  graphQL?: { name?: string; singularName?: string }
  isGlobal?: boolean
  slug: string
  trash?: boolean
  upload?: unknown
  versions?: unknown
}

type Leaf = { blocks: { at: string; slug: string }[]; field: Field; many: boolean; path: string }

export type Pair = { key: string; shape: string; value: string }

export type Asked = { graphql?: Part[]; kind: string; mangled?: number; pairs: Pair[]; path: string }

export type Purpose = { apps?: string[]; area: string; databases?: string[]; difference?: string; reason: string; request?: string }

type Request = RequestInit & { path: string }

export type Difference = { asked: string; count: number; difference: string }

export const generator = (seed: number) => {
  let state = seed >>> 0
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0
    let t = state
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32
  }
  const below = (limit: number) => Math.floor(next() * limit)
  return {
    below,
    chance: (probability: number) => next() < probability,
    pick: <T>(items: readonly T[]): T => items[below(items.length)]!,
  }
}

export type Random = ReturnType<typeof generator> & { richText?: () => object }

export const readConfig = (text: string) => {
  const named = new Map<string, Block>()
  const config = JSON.parse(text, (key, value) => {
    if (!['blockReferences', 'blocks'].includes(key) || !Array.isArray(value)) {
      return value
    }
    return value.map((block) => {
      if (typeof block !== 'string') {
        return block
      }
      const known = named.get(block) ?? { fields: [], slug: block }
      named.set(block, known)
      return known
    })
  })
  for (const block of config.blocks ?? []) {
    Object.assign(named.get(block.slug) ?? {}, block)
  }
  return config
}

const groups = ['collapsible', 'group', 'row', 'tab']

const blocksOf = (field: Field, depth: number) =>
  depth < 4 ? [...(field.blocks ?? []), ...(field.blockReferences ?? [])] : []

const leavesOf = (fields: Field[] = [], prefix = '', depth = 0, many = false, blocks: Leaf['blocks'] = []): Leaf[] =>
  fields.flatMap((field) => {
    const at = field.name ? `${prefix}${field.name}` : prefix.slice(0, -1)
    const inside = at ? `${at}.` : ''
    if (field.type === 'blocks') {
      return blocksOf(field, depth).flatMap((block) =>
        leavesOf(block.fields, inside, depth + 1, true, [...blocks, { at, slug: block.slug }]),
      )
    }
    if (field.type === 'tabs') {
      return leavesOf((field.tabs ?? []).map((tab) => ({ ...tab, type: 'tab' })), prefix, depth, many, blocks)
    }
    if (field.type === 'array' || groups.includes(field.type)) {
      return leavesOf(field.fields, inside, depth, many || field.type === 'array', blocks)
    }
    return field.name ? [{ blocks, field, many: many || Boolean(field.hasMany), path: at }] : []
  })

export const words = ['alpha', 'Beta', 'gamma delta', 'ünï', '100%', 'a_b', "it's", '"quoted"', 'back\\slash', '0', 'true']

const valueFor = (random: Random, field: Field, ids: Map<string, unknown[]>): unknown => {
  const many = (make: () => unknown) =>
    field.hasMany
      ? [...new Map(Array.from({ length: random.below(3) + 1 }, make).map((one) => [JSON.stringify(one), one])).values()]
      : make()
  switch (field.type) {
    case 'checkbox':
      return random.chance(0.5)
    case 'code':
    case 'text':
    case 'textarea':
      return many(() => random.pick(words))
    case 'date':
      return new Date(Date.UTC(2000 + random.below(30), random.below(12), 1 + random.below(28))).toISOString()
    case 'email':
      return `user${random.below(20)}@example.com`
    case 'json':
      return { list: [random.below(5)], word: random.pick(words) }
    case 'number':
      return many(() => random.pick([-1.5, 0, 1, 2, 10, 1000]))
    case 'point':
      return [random.below(360) - 180, random.below(180) - 90]
    case 'radio':
    case 'select':
      return many(() => {
        const option = random.pick(field.options ?? [''])
        return typeof option === 'string' ? option : option.value
      })
    case 'relationship':
    case 'upload':
      return many(() => {
        const relationTo = [field.relationTo!].flat()
        const slug = random.pick(relationTo)
        const id = random.pick(ids.get(slug) ?? [null])
        return Array.isArray(field.relationTo) && id !== null ? { relationTo: slug, value: id } : id
      })
    case 'richText':
      return random.richText?.()
    default:
      return undefined
  }
}

export const documentFor = (random: Random, fields: Field[] = [], ids: Map<string, unknown[]>, depth = 0): object => {
  const data: Record<string, unknown> = {}
  for (const field of fields) {
    if (/^(createdAt|deletedAt|updatedAt)$|_order$/.test(field.name ?? '') || random.chance(0.2)) {
      continue
    }
    if (field.type === 'tabs') {
      Object.assign(data, documentFor(random, (field.tabs ?? []).map((tab) => ({ ...tab, type: 'tab' })), ids, depth))
    } else if (field.type === 'array') {
      data[field.name!] = Array.from({ length: random.below(3) }, () => documentFor(random, field.fields, ids, depth))
    } else if (field.type === 'blocks') {
      const blocks = blocksOf(field, depth)
      data[field.name!] = Array.from({ length: blocks.length && random.below(3) }, () => {
        const block = random.pick(blocks)
        return { ...documentFor(random, block.fields, ids, depth + 1), blockType: block.slug }
      })
    } else if (groups.includes(field.type)) {
      const inner = documentFor(random, field.fields, ids, depth)
      field.name ? (data[field.name] = inner) : Object.assign(data, inner)
    } else if (field.name === 'id') {
      data.id = field.type === 'number' ? random.below(1e6) : `id-${random.below(1e6)}`
    } else if (field.name) {
      data[field.name] = valueFor(random, field, ids)
    }
  }
  return data
}

const operators = [
  'equals',
  'not_equals',
  'in',
  'not_in',
  'all',
  'exists',
  'greater_than',
  'greater_than_equal',
  'less_than',
  'less_than_equal',
  'like',
  'not_like',
  'contains',
  'intersects',
  'within',
  'near',
]

export const odd = ['', ' ', 'null', 'undefined', 'true', 'false', '0', '-1', '1e999', 'NaN', '%', '_', '\\', "'", '"', '[]', '{}', '1,2', '2020', '2020-01-01', 'x'.repeat(50)]

const pair = (key: string, value: string, name = key): Pair => ({
  key,
  shape: `${name}=${odd.includes(value) ? 'odd' : ''}`,
  value,
})

const flat = (value: unknown): string =>
  value && typeof value === 'object'
    ? String((value as { value?: unknown }).value ?? JSON.stringify(value))
    : String(value)

const conditions = (
  random: Random,
  leaves: Leaf[],
  ids: Map<string, unknown[]>,
  prefix: string,
  depth: number,
): Pair[] => {
  if (depth < 3 && random.chance(0.3)) {
    const key = random.pick(['and', 'or'])
    return Array.from({ length: 1 + random.below(3) }, (_, index) =>
      conditions(random, leaves, ids, `${prefix}[${key}][${index}]`, depth + 1),
    ).flat()
  }
  const { blocks, field, path: at } = random.pick(leaves)
  const sample = () => {
    if (random.chance(0.2)) {
      return random.pick(odd)
    }
    const value = field.name === 'id' ? random.pick([...ids.values()].flat()) : valueFor(random, field, ids)
    return flat(Array.isArray(value) && field.type !== 'point' ? value[0] : value)
  }
  const name = random.chance(0.03) ? `${at}.nope` : at
  const operator = random.chance(0.02) ? 'nope' : random.pick(operators)
  const key = `${prefix}[${name}][${operator}]`
  const isShared = leaves.filter((leaf) => leaf.path === at).length > 1
  const isElsewhere = blocks.some(({ at, slug }) =>
    leaves.some((leaf) => leaf.blocks.some((other) => other.slug === slug && other.at !== at)),
  )
  const shape = [
    `${field.type}${name === at ? '' : '.nope'}`,
    ...(isShared ? ['of several blocks'] : []),
    ...(isElsewhere ? ['of a block in several fields'] : []),
    operator,
  ].join(' ')
  if (operator === 'exists') {
    return [pair(key, random.pick(['true', 'false', ...odd]), shape)]
  }
  if (['all', 'in', 'not_in'].includes(operator)) {
    const values = Array.from({ length: 1 + random.below(3) }, sample)
    return random.chance(0.3)
      ? [pair(key, values.join(','), shape)]
      : values.map((value, index) => pair(`${key}[${index}]`, value, `${shape}[]`))
  }
  if (operator === 'near') {
    const [distances, nearest] = [['1000', '10000000', ''], ['0', '500', '']].map(random.pick)
    return [pair(key, `${sample()},${distances},${nearest}`, shape)]
  }
  return [pair(key, sample(), shape)]
}

export const ask = (random: Random, collections: Collection[], ids: Map<string, unknown[]>): Asked => {
  const collection = random.pick(collections)
  const leaves = leavesOf(collection.fields)
  const pairs: Pair[] = []
  const add = (probability: number, key: string, values: string[]) => {
    if (random.chance(probability)) {
      const value = random.pick(values)
      pairs.push({ key, shape: `${key}=${value}`, value })
    }
  }
  const kind = random.pick(['', '', '', '', '/count', '/id'])
  if (kind !== '/id') {
    for (let left = random.below(3); left > 0; left--) {
      pairs.push(...conditions(random, leaves, ids, 'where', 0))
    }
    add(0.3, 'limit', ['0', '1', '2', '5', '-1', '1.5', 'x', ''])
    add(0.2, 'page', ['1', '2', '3', '0', '-1', '99', 'x', ''])
    add(0.1, 'pagination', ['false', 'true', '0', ''])
    if (random.chance(0.4)) {
      const { field, many, path: at } = random.pick(leaves)
      const name = random.chance(0.1) ? 'nope' : at
      const direction = random.pick(['', '-'])
      pairs.push({
        key: 'sort',
        shape: `sort ${name === at ? field.type : name}${many ? ' many' : ''}`,
        value: `${direction}${name},id`,
      })
    }
  }
  add(0.4, 'depth', ['0', '1', '2', '-1', '11', 'x', ''])
  const values = random.pick([['true'], ['true', '1'], ['false', '']])
  for (let left = random.below(3); left > 0; left--) {
    const { path: at } = random.pick(leaves)
    const value = random.pick(values)
    pairs.push({ key: `select[${at.replaceAll('.', '][')}]`, shape: `select=${value}`, value })
  }
  add(0.05, 'draft', ['true', 'false', 'x'])
  add(0.05, 'trash', ['true', 'false', 'x'])
  add(0.05, 'locale', ['en', 'es', 'all', '*', 'nope', ''])
  add(0.05, random.pick(['fallback-locale', 'fallbackLocale']), ['none', 'false', 'en', ''])

  const id = random.chance(0.8) ? random.pick(ids.get(collection.slug) ?? ['1']) : random.pick(['0', 'nope', '99999999999', '1.5'])
  return {
    kind,
    mangled: random.chance(0.1) ? random.below(2 ** 31) : undefined,
    pairs,
    path: `/${collection.slug}${kind === '/id' ? `/${encodeURIComponent(String(id))}` : kind}`,
  }
}

const smaller = function* (asked: Asked): Generator<Asked> {
  for (let index = asked.pairs.length - 1; index >= 0; index--) {
    yield { ...asked, pairs: asked.pairs.toSpliced(index, 1) }
  }
  for (const graphql of smallerParts(asked.graphql ?? [])) {
    yield { ...asked, graphql }
  }
}

export const write = ({ graphql, mangled, pairs, path: at }: Asked) => {
  if (graphql) {
    return print(graphql)
  }
  let query = pairs.map(({ key, value }) => `${key}=${encodeURIComponent(value)}`).join('&')
  if (mangled !== undefined && query) {
    const random = generator(mangled)
    for (let left = 1 + random.below(3); left > 0; left--) {
      const position = random.below(query.length)
      const middle = random.pick(['', '[', ']', '[]', '=', '&', '%', '.', '%5B', '%00', '[0]', '[99]', '+', ';'])
      query = query.slice(0, position) + middle + query.slice(position + random.below(3))
    }
  }
  return query ? `${at}?${query}` : at
}

const unique = (items: unknown[]) => [...new Map(items.map((item) => [JSON.stringify(item), item])).values()]

export const differences = (a: any, b: any, at: string): string[] => {
  if (Object.is(a, b)) {
    return []
  }
  if (a && b && typeof a === 'object' && typeof b === 'object' && Array.isArray(a) === Array.isArray(b)) {
    if (Array.isArray(a) && a.length !== b.length) {
      const once = unique(a)
      const twice = once.length < a.length && !differences(once, b, at).length ? ', some twice' : ''
      return [`${at}: Payload ${a.length} items${twice}, Cargohold ${b.length} items`]
    }
    if (a.hasNextPage && Array.isArray(a.docs) && Array.isArray(b.docs)) {
      const once = unique(a.docs)
      const docs = b.docs.slice(0, once.length)
      if (once.length < a.docs.length && differences(a.docs, b.docs, at).length && !differences(once, docs, at).length) {
        a = { ...a, hasNextPage: b.hasNextPage ?? true }
        b = { ...b, docs }
      }
    }
    return [...new Set([...Object.keys(a), ...Object.keys(b)])].flatMap((key) =>
      differences(a[key], b[key], `${at}.${key}`),
    )
  }
  const show = (value: unknown) => (JSON.stringify(value) ?? 'nothing').slice(0, 200)
  return [`${at}: Payload ${show(a)}, Cargohold ${show(b)}`]
}

const decode = (text: string) =>
  text.replace(/(%[\da-f]{2})+/gi, (code) => Buffer.from(code.replaceAll('%', ''), 'hex').toString())

export const hasFailed = ({ body, status }: Answer) =>
  status === 500 ||
  Boolean(
    (body as any)?.errors?.some?.(
      (error: any) =>
        error?.isPublic === false ||
        error?.extensions?.statusCode === 500 ||
        /^Cannot (read|set) properties of|is not (a function|iterable)/.test(error?.message),
    ),
  )

export const compareAnswers = (payload: Answer, cargohold: Answer) => {
  if (hasFailed(payload) && cargohold.status !== 0) {
    return []
  }
  if (payload.status !== cargohold.status) {
    return [
      `status: Payload ${payload.status}, Cargohold ${cargohold.status || 'no answer'} ${JSON.stringify(cargohold.body).slice(0, 200)}`,
    ]
  }
  return differences(inOrder(payload.body), inOrder(cargohold.body), 'body')
}

const sorted = (message: string) => {
  const [start, names = ''] = message.split(': ')
  return `${start}: ${names.split(', ').sort().join(', ')}`
}

const byPath = (a: { path?: string }, b: { path?: string }) => (`${a.path}` < `${b.path}` ? -1 : 1)

const inOrder = (body: any) => {
  const error = body?.errors?.[0]
  if (typeof error?.path === 'string') {
    return { ...body, errors: body.errors.toSorted(byPath) }
  }
  if (typeof error?.message === 'string' && error.message.startsWith('The following field')) {
    const invalid = { ...error.data, errors: error.data?.errors?.toSorted(byPath) }
    return { ...body, errors: [{ ...error, data: error.data && invalid, message: sorted(error.message) }] }
  }
  if (error?.name !== 'QueryError' || !(error.data?.length > 1)) {
    return body
  }
  const { message, ...rest } = error
  return { ...body, errors: [{ ...rest, data: error.data.map(({ path }: { path: string }) => path).sort() }] }
}

const describe = (asked: Asked) => {
  const written = write(asked)
  const parts = written.split(/[?&]/)
  const shapes = asked.pairs.map(({ key, shape, value }) => {
    const [part, ...others] = parts.filter((part) => part.startsWith(`${key}=`))
    const isWhole = part === `${key}=${encodeURIComponent(value)}` && !others.length
    return isWhole ? shape : shape.replace(/=$/, '=odd')
  })
  return [decode(written), ...shapes, ...shapesOf(asked.graphql ?? [])].join('\n')
}

export const purposeOf = (purposes: Purpose[], asked: Asked | string, difference: string) => {
  const request = typeof asked === 'string' ? asked : describe(asked)
  const isFailure = /^([\w ]+: )?status: Payload \d+, Cargohold (5|no answer)/.test(difference)
  return purposes.find(
    (purpose) =>
      (purpose.difference || !isFailure) &&
      new RegExp(purpose.request ?? '', 'm').test(request) && new RegExp(purpose.difference ?? '').test(difference),
  )
}

export const writeDatabaseAdapter = (database: string) =>
  $`node --import tsx --input-type=module -e ${`import { generateDatabaseAdapter } from './test/dbAdapters.ts'; generateDatabaseAdapter('${database}')`}`
    .cwd(payloadDir)
    .quiet()

export const withServers = async <T>(
  { app, database, ownDatabases = false }: { app: string; database: string; ownDatabases?: boolean },
  use: (both: {
    api: string
    broken: Difference[]
    call: (method: string, args: (side: number) => object) => Promise<[any, any]>
    collections: Collection[]
    config: any
    loggedIn: boolean
    post: (query: string) => Request
    schema?: Schema
    send: (request: (side: number) => Promise<Request> | Request) => Promise<[Answer, Answer]>
    share: () => Promise<void>
    stayLoggedIn: () => Promise<void>
  }) => Promise<T>,
) => {
  const name = app.replaceAll('/', '__')
  const folder = path.join(resultsDir, ownDatabases ? 'writes' : 'random', name)
  await rm(folder, { force: true, recursive: true })
  await mkdir(folder, { recursive: true })
  await $`git clean -fdxq test/${app.split('/')[0]}`.cwd(payloadDir)
  if (app === 'lexical-mdx' && !ownDatabases) {
    await symlink(path.join(payloadDir, 'test', app, 'sampleDocs'), path.join(folder, 'sampleDocs'))
  }
  if (app === 'upload-transformers') {
    await cp(path.join(payloadDir, 'test', app, 'image.png'), path.join(folder, 'image.png'))
  }
  const create = async (prefix: string) => ({
    ...(await createDatabase(database, `${prefix}_${name.replace(/\W/g, '_')}`, folder)),
    NODE_ENV: 'test',
    PAYLOAD_DATABASE: database,
  })
  const basePath = app === 'base-path' ? '/cms' : ''
  const prefix = ownDatabases ? 'writes' : 'random'
  const env = await create(prefix)
  const own = ownDatabases || database === 'sqlite' ? await create(`${prefix}_too`) : env
  const payload = new Server(
    [path.join(compatDir, 'loopback.sh'), app, '--dir', folder],
    { ...env, PAYLOAD_DROP_DATABASE: 'true' },
    path.join(folder, 'payload'),
  )
  const cargohold = new Server(
    ['bash', '-c', 'ulimit -v 4194304; exec "$0" "$@"', process.env.CARGOHOLD_TESTAPP!, app, '--dir', folder],
    {
      ...own,
      ...(basePath ? { NEXT_BASE_PATH: basePath } : {}),
      DATABASE_URL: Object.values(own)[0]!,
      PAYLOAD_DROP_DATABASE: String(ownDatabases),
    },
    path.join(folder, 'cargohold'),
  )
  try {
    await payload.start()
    await cargohold.start()

    const config = readConfig(await (await fetch(`${cargohold.url}/__test/config`)).text())
    const collections = (config.collections as Collection[]).filter(
      ({ slug, upload }) => (ownDatabases || !upload) && !slug.startsWith('payload-'),
    )
    if (!collections.length && !(ownDatabases && config.globals?.length)) {
      return
    }

    const writers = ownDatabases ? [payload, cargohold] : [payload]
    const broken: Difference[] = []
    const call = async (method: string, args: (side: number) => object) => {
      const [one, other] = await Promise.all(
        writers.map(async (server, side) => {
          const asked = JSON.stringify({ args: args(side), method, target: 'payload' })
          const { body } = await server.send('/__test/call', { body: asked, method: 'POST' })
          const isAnswered = typeof (body as any)?.ok === 'boolean'
          return { answer: isAnswered ? body : { error: { message: 'no answer' }, ok: false }, asked, isAnswered }
        }),
      )
      if (one!.isAnswered && other?.isAnswered === false) {
        broken.push({ asked: other.asked, count: 1, difference: `${method}: Payload an answer, Cargohold no answer` })
      }
      return [one!.answer, other?.answer] as [any, any]
    }

    const email = 'dev@payloadcms.com'
    const { auth } = (config.collections as Collection[]).find(({ slug }) => slug === config.admin.user)!
    const login = { ...((auth as any)?.loginWithUsername ? { username: 'dev' } : { email }), password: 'test' }
    await call('create', () => ({ collection: config.admin.user, data: { email, ...login }, overrideAccess: true }))
    const { api } = config.routes
    const logIn = () =>
      Promise.all(
        writers.map(async ({ url }, side) => {
          const session = await fetch(`${url}${side ? basePath : ''}${api}/${config.admin.user}/login`, {
            body: JSON.stringify(login),
            headers: { 'Content-Type': 'application/json' },
            method: 'POST',
          })
          return ((await session.json()) as { token?: string }).token
        }),
      )
    let tokens = await logIn()
    const headersOf = (side: number) => {
      const token = tokens[side] ?? tokens[0]
      return token ? { Authorization: `JWT ${token}` } : undefined
    }
    const post = (query: string) => ({
      body: JSON.stringify({ query }),
      headers: { 'Content-Type': 'application/json' },
      method: 'POST',
      path: `${api}${config.routes.graphQL}`,
    })
    const send = (request: (side: number) => Promise<Request> | Request) =>
      Promise.all(
        [payload, cargohold].map(async (server, side) => {
          const { headers, path: at, ...rest } = await request(side)
          return server.send(side ? `${basePath}${at}` : at, { ...rest, headers: { ...headersOf(side), ...headers } })
        }),
      ) as Promise<[Answer, Answer]>
    const isKnown = async () =>
      (await send(() => ({ path: `${api}/${config.admin.user}/me` }))).every(({ body }) => (body as any)?.user)
    const share = async () => {
      if (database === 'sqlite' && !ownDatabases) {
        await payload.send(`${api}/payload-llm-instructions`, { headers: headersOf(0) })
        await cargohold.restart(() => copySQLite(Object.values(env)[0]!, Object.values(own)[0]!))
      }
    }
    const wasKnown = await isKnown()
    const stayLoggedIn = async () => {
      if (!wasKnown || (await isKnown())) {
        return
      }
      tokens = await logIn()
      if (!(await isKnown())) {
        throw new Error('A write took the login away')
      }
    }
    const types = ((await send(() => post(schemaQuery)))[0].body as any)?.data?.__schema.types as SchemaType[] | undefined
    return await use({
      api,
      broken,
      call,
      collections,
      config,
      loggedIn: Boolean(tokens[0]),
      post,
      schema: types && new Map(types.map((type) => [type.name, type])),
      send,
      share,
      stayLoggedIn,
    })
  } finally {
    payload.stop()
    cargohold.stop()
  }
}

const withDocuments = async <T>(
  { app, database, seed }: { app: string; database: string; seed: number },
  use: (both: {
    documents: number
    filled: Collection[]
    get: (query: string) => Promise<[Answer, Answer]>
    ids: Map<string, unknown[]>
    loggedIn: boolean
    schema?: Schema
  }) => Promise<T>,
) =>
  withServers({ app, database }, async ({ api, call, collections, loggedIn, post, schema, send, share }) => {
    const random = generator(seed)
    const ids = new Map<string, unknown[]>()
    const refused: string[] = []
    for (let round = 0; round < 15; round++) {
      for (const { auth, fields, slug } of collections) {
        const data = { ...documentFor(random, fields, ids), ...(auth ? { password: 'test' } : {}) }
        const [{ error, ok, result }] = await call('create', () => ({
          collection: slug,
          data,
          depth: 0,
          overrideAccess: true,
        }))
        ok ? ids.set(slug, [...(ids.get(slug) ?? []), result.id]) : refused.push(`${slug}: ${error.message}`)
      }
    }
    const filled = collections.filter(({ slug }) => ids.has(slug))
    if (!filled.length) {
      throw new Error(`Payload accepted none of the ${refused.length} random documents, ${refused[0]}`)
    }
    await share()

    const get = async (asked: string) => {
      if (!asked.startsWith('{')) {
        return send(() => ({ path: `${api}${asked}` }))
      }
      const answers = await send(() => post(asked))
      return answers.map(({ body, status }) => ({ body: withoutOrder(body), status })) as [Answer, Answer]
    }
    return use({ documents: [...ids.values()].flat().length, filled, get, ids, loggedIn, schema })
  })

export const nameIds = (asked: string, ids: Map<string, unknown[]>) =>
  asked.replace(/[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}|[\da-f]{24}/g, (id) => {
    const [slug, all] = [...ids].find(([, all]) => all.includes(id)) ?? []
    return all ? `document ${all.indexOf(id) + 1} of ${slug}` : id
  })

export const findIds = (asked: string, ids: Map<string, unknown[]>) =>
  asked.replace(/document (\d+) of ([\w-]+)/g, (name, number, slug) => String(ids.get(slug)?.[number - 1] ?? name))

export const askBoth = (app: string, database: string, seed: number, queries: string[]) =>
  withDocuments({ app, database, seed }, async ({ get, ids }) => {
    const answers = []
    for (const query of queries) {
      const [payload, cargohold] = await get(findIds(query, ids))
      answers.push({ cargohold, differences: compareAnswers(payload, cargohold), payload, query })
    }
    return answers
  })

export const compareRandomRequests = ({
  app,
  database,
  purposes,
  seconds,
  seed,
}: {
  app: string
  database: string
  purposes: Purpose[]
  seconds: number
  seed: number
}) =>
  withDocuments({ app, database, seed }, async ({ documents, filled, get, ids, loggedIn, schema }) => {
    let accepted = 0
    let unanswered = 0
    let queue: Promise<unknown> = Promise.resolve()
    const onPurpose = new Map<Purpose, number>()
    const alone = (query: string) => {
      const answers = queue.then(() => get(query))
      queue = answers.catch(() => {})
      return answers
    }
    const check = async (asked: Asked) => {
      const query = write(asked)
      let [a, b] = await get(query)
      if (a.status === 0 || b.status === 0) {
        ;[a, b] = await alone(query)
      }
      if (a.status === 0) {
        unanswered++
        return
      }
      if (a.status === 200) {
        accepted++
      }
      const used = new Set<Purpose>()
      const unexplained = (difference: string) => {
        const purpose = purposeOf(purposes, asked, difference)
        purpose && used.add(purpose)
        return !purpose
      }
      let found = compareAnswers(a, b).find(unexplained)
      if (found && b.status !== 0) {
        const [again, other] = await get(query)
        found = compareAnswers(a, again).length ? undefined : compareAnswers(again, other).find(unexplained)
      }
      for (const purpose of found ? [] : used) {
        onPurpose.set(purpose, (onPurpose.get(purpose) ?? 0) + 1)
      }
      return found
    }

    const found = new Map<string, Difference>()
    const end = Date.now() + seconds * 1000
    let requests = 0
    const work = async () => {
      while (Date.now() < end) {
        const random = generator(seed + ++requests)
        const asked =
          schema && random.chance(0.3)
            ? { graphql: askGraphQL(random, schema, [...ids.values()].flat()), kind: 'graphql', pairs: [], path: '/graphql' }
            : ask(random, filled, ids)
        let text = await check(asked)
        if (!text) {
          continue
        }
        let smallest: Asked = asked
        let left = 60
        for (let isSmaller = true; isSmaller; ) {
          isSmaller = false
          for (const candidate of smaller(smallest)) {
            const still = left-- > 0 && (await check(candidate))
            if (still) {
              smallest = candidate
              text = still
              isSmaller = true
              break
            }
          }
        }
        const whole = text.includes('Cargohold no answer')
          ? `no answer ${smallest.path.split('/')[1]}`
          : text.match(/"[^"]* is not implemented yet"/)?.[0]
        const shape =
          whole ??
          [
            smallest.kind,
            ...(smallest.mangled === undefined ? smallest.pairs.map((pair) => pair.shape).sort() : ['mangled']),
            text.replace(/\d+/g, 'N').split(', Cargohold N ')[0]!.replace(/: Payload .*/, ''),
          ].join(' ')
        const known = found.get(shape)
        known ? known.count++ : found.set(shape, { asked: nameIds(write(smallest), ids), count: 1, difference: text })
      }
    }
    await Promise.all(Array.from({ length: 8 }, work))
    if (!accepted) {
      throw new Error(`Payload answered none of the ${requests} requests with 200`)
    }
    return {
      accepted,
      differences: [...found]
        .sort(([a, one], [b, other]) =>
          Number(b.startsWith('no answer')) - Number(a.startsWith('no answer')) || other.count - one.count)
        .map(([, difference]) => difference),
      documents,
      loggedIn,
      onPurpose,
      requests,
      unanswered,
    }
  })
