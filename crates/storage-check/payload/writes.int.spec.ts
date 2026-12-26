import { appendFileSync } from 'node:fs'
import path from 'node:path'
import { isDeepStrictEqual } from 'node:util'
import { expect, test } from 'vitest'

const testDir = path.resolve(import.meta.dirname, '..')
const steps = Number(process.env.STORAGE_CHECK_STEPS ?? 80)
const seed = Number(process.env.STORAGE_CHECK_SEED ?? 1)

const generator = (seed: number) => {
  let state = seed >>> 0
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0
    let t = Math.imul(state ^ (state >>> 15), state | 1)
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

type Random = ReturnType<typeof generator>
type Ids = Map<string, unknown[]>

const words = ['', 'alpha', 'Beta', 'gamma delta', 'ünï', '100%', "it's", '"quoted"', 'back\\slash', '0', 'true', 'null', '{a,b}', ' ']
const left = ['_order', 'createdAt', 'id', 'updatedAt']
const instants = ['2020-01-01T00:00:00.000Z', '2021-06-15T12:34:56.789Z', '1969-12-31T23:59:59.001Z', '2024-02-29T00:00:00.500Z']
const generated = /^([0-9a-f]{24}|[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12})$/
const ours = '00000000'

let counter = 0

const rowId = () => ours + (++counter).toString(16).padStart(16, '0')

const valueFor = (random: Random, field: any, ids: Ids): any => {
  const some = (make: () => unknown) =>
    field.hasMany ? Array.from({ length: random.below(4) }, make) : make()
  switch (field.type) {
    case 'checkbox':
      return random.chance(0.5)
    case 'code':
    case 'slug':
    case 'text':
    case 'textarea':
      return some(() => (field.unique && random.chance(0.8) ? `value ${++counter}` : random.pick(words)))
    case 'date':
      return random.pick(instants)
    case 'email':
      return field.unique && random.chance(0.8) ? `user${++counter}@example.com` : `user${random.below(5)}@example.com`
    case 'json':
    case 'richText':
      return random.pick<unknown>([{ a: [1, null, { b: 'ü' }] }, [], {}, [1, 2], 'text', 5, false, { root: { children: [] } }])
    case 'number':
      return some(() => (field.unique ? ++counter : random.pick([-1.5, 0, 1, 2, 1000, 0.1, 1e15])))
    case 'point':
      return [random.below(360) - 180, random.below(180) - 90]
    case 'radio':
    case 'select': {
      const options = field.options.map((option: any) => (typeof option === 'string' ? option : option.value))
      const picked = some(() => random.pick(options)) as any
      return field.hasMany ? [...new Set(picked)] : picked
    }
    case 'relationship':
    case 'upload': {
      const values = Array.from({ length: field.hasMany ? random.below(4) : 1 }, () => {
        const relationTo = random.pick([field.relationTo].flat())
        const known = ids.get(relationTo) ?? []
        const id = known.length ? random.pick(known) : null
        return id !== null && Array.isArray(field.relationTo) ? { relationTo, value: id } : id
      }).filter((value) => value !== null)
      return field.hasMany ? values : (values[0] ?? null)
    }
  }
}

const isRelation = ({ type }: any) => type === 'relationship' || type === 'upload'

const rowsFor = (random: Random, make: () => object) =>
  Array.from({ length: random.below(4) }, () => ({ id: rowId(), ...make() }))

const dataFor = (
  random: Random,
  { blocks, fields, ids, isCreate, isLocalized = false, locales }: {
    blocks: Record<string, any>
    fields: any[]
    ids: Ids
    isCreate: boolean
    isLocalized?: boolean
    locales?: string[]
  },
): Record<string, any> => {
  const data: Record<string, any> = {}
  for (const field of fields) {
    if (!field.name || field.virtual || field.type === 'join' || left.includes(field.name)) {
      continue
    }
    const inLocales = Boolean(field.localized && !isLocalized && locales)
    const nested = { blocks, ids, isCreate, isLocalized: isLocalized || inLocales, locales }
    const make = () => {
      if (field.type === 'group' || field.type === 'tab') {
        return dataFor(random, { ...nested, fields: field.flattenedFields })
      }
      if (!field.required && random.chance(0.12)) {
        return field.type === 'blocks' ? [] : null
      }
      if (field.type === 'array') {
        return rowsFor(random, () => dataFor(random, { ...nested, fields: field.flattenedFields, isCreate: true }))
      }
      if (field.type === 'blocks') {
        const choices = field.blocks
          .map((block: any) => (typeof block === 'string' ? blocks[block] : block))
          .filter(({ slug }: any) => !/^[^_]+_\d+$/.test(slug))
        return choices.length
          ? rowsFor(random, () => {
              const block = random.pick<any>(choices)
              return {
                ...(random.chance(0.3) && { blockName: random.pick(words) }),
                ...dataFor(random, { ...nested, fields: block.flattenedFields, isCreate: true }),
                blockType: block.slug,
              }
            })
          : []
      }
      return valueFor(random, field, ids)
    }
    if (random.chance(field.required && isCreate ? 0.01 : 0.25)) {
      continue
    }
    if (inLocales) {
      const chosen = locales!.filter(() => random.chance(field.required && isCreate ? 0.95 : 0.6))
      if (chosen.length) {
        data[field.name] = Object.fromEntries(chosen.map((locale) => [locale, make()]))
      }
    } else {
      data[field.name] = make()
    }
  }
  return data
}

const show = (value: unknown) => (JSON.stringify(value) ?? 'nothing').slice(0, 1000)

const difference = (a: any, b: any, at: string, locales: string[] = []): string | undefined => {
  const isLostGroup = a === undefined && b && !Array.isArray(b) && locales.includes(at.split('.').pop()!)
  if (Object.is(a, b) || isLostGroup) {
    return
  }
  if (a && b && typeof a === 'object' && typeof b === 'object' && Array.isArray(a) === Array.isArray(b)) {
    for (const key of new Set([...Object.keys(a), ...Object.keys(b)])) {
      const found = difference(a[key], b[key], `${at}.${key}`, locales)
      if (found) {
        return found
      }
    }
    return
  }
  return `${at}: Payload ${show(a)}, Cargohold ${show(b)}`
}

const comparable = (value: any): any => {
  if (typeof value === 'string') {
    if (generated.test(value) && !value.startsWith(ours)) {
      return '<id>'
    }
    return /^20\d\d-\d\d-\d\dT/.test(value) && Math.abs(Date.now() - Date.parse(value)) < 3_600_000 ? '<now>' : value
  }
  if (Array.isArray(value)) {
    return value.map(comparable)
  }
  return value && typeof value === 'object'
    ? Object.fromEntries(Object.entries(value).map(([key, item]) => [key, comparable(item)]))
    : value
}

const translate = (value: any, known: Map<unknown, unknown>): any => {
  if (Array.isArray(value)) {
    return value.map((item) => translate(item, known))
  }
  if (value && typeof value === 'object') {
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, translate(item, known)]))
  }
  return known.get(value) ?? value
}

const rowsOf = async (adapter: any, tables: string[]) => {
  const schema = adapter.schemaName ?? 'public'
  const { rows } = await adapter.pool.query(
    tables.map((name) => `SELECT '${name}' AS name, to_jsonb(t) AS row FROM "${schema}"."${name}" t`).join(' UNION ALL '),
  )
  const stored: Record<string, string[]> = {}
  for (const { name, row } of rows) {
    ;(stored[name] ??= []).push(JSON.stringify(comparable(row)))
  }
  for (const list of Object.values(stored)) {
    list.sort()
  }
  return stored
}

const copySequences = async (from: any, to: any) => {
  const schema = from.schemaName ?? 'public'
  const { rows } = await from.pool.query(`SELECT sequencename AS name, last_value AS value FROM pg_sequences WHERE schemaname = '${schema}'`)
  for (const { name, value } of rows) {
    await to.pool.query(`SELECT setval('"${schema}"."${name}"', $1, $2)`, [value ?? 1, value !== null])
  }
}

const attempt = async (adapter: any, method: string, args: any) => {
  const transactionID = await adapter.beginTransaction()
  const end = (commit: boolean) => adapter[commit ? 'commitTransaction' : 'rollbackTransaction'](transactionID)
  try {
    const result = await adapter[method]({ ...args, req: { transactionID } })
    return { end, result: JSON.parse(JSON.stringify(result ?? null)) }
  } catch (error: any) {
    return { end, error }
  }
}

const keep = (ids: Ids, slug: string, docs: any[]) => {
  const remaining = new Set(docs.map(({ id }) => id))
  ids.set(slug, (ids.get(slug) ?? []).filter((id) => remaining.has(id)))
}

const byContent = (result: any) =>
  Array.isArray(result) ? result.map((item) => JSON.stringify(item)).sort().map((item) => JSON.parse(item)) : result

// Payload answers an update of the main row without related and translated values if there is a point
const leavesOut = (config: any, { collection, data, slug }: any) =>
  data &&
  [...config.collections, ...config.globals]
    .find((entity: any) => entity.slug === (collection ?? slug))
    .flattenedFields.some(({ type }: any) => type === 'point')

const pickKnown = (value: any, known: any): any =>
  Array.isArray(value)
    ? value.map((item, index) => pickKnown(item, known?.[index]))
    : value && known && Object.fromEntries(Object.entries(value).filter(([key]) => key in known))

const notNullViolation = '23502'
const syntaxError = '42601'

const describeError = (error: any) =>
  error && {
    name: error.name === 'ValidationError' ? error.name : 'Error',
    paths: error.name === 'ValidationError' ? error.data?.errors?.map(({ path }: any) => path) : undefined,
  }

const operation = (random: Random, config: any, ids: Ids, versionIds: Ids): any => {
  const locales = config.localization ? config.localization.localeCodes : undefined
  const blocks = Object.fromEntries((config.blocks ?? []).map((block: any) => [block.slug, block]))
  const make = (fields: any[], isCreate: boolean) => dataFor(random, { blocks, fields, ids, isCreate, locales })
  const times = () => (random.chance(0.5) ? { updatedAt: new Date().toISOString() } : {})

  if (config.globals.length && random.chance(0.2)) {
    const global = random.pick<any>(config.globals)
    if (global.versions && random.chance(0.5)) {
      const now = new Date().toISOString()
      return ['createGlobalVersion', {
        autosave: random.chance(0.3),
        createdAt: now,
        globalSlug: global.slug,
        updatedAt: now,
        versionData: { ...make(global.flattenedFields, true), createdAt: now, updatedAt: now },
      }]
    }
    return ['updateGlobal', { slug: global.slug, data: make(global.flattenedFields, false) }]
  }

  const collection = random.pick<any>(config.collections)
  const { slug } = collection
  const known = ids.get(slug) ?? []
  const customId = collection.flattenedFields.find((field: any) => field.name === 'id')
  const withId = customId && { id: customId.type === 'number' ? ++counter : `id ${++counter}` }

  if (known.length < 2 || random.chance(0.35)) {
    return ['create', { collection: slug, data: { ...make(collection.flattenedFields, true), ...withId } }]
  }
  const id = random.pick(known)
  if (collection.versions && random.chance(0.4)) {
    const versions = versionIds.get(slug) ?? []
    const now = new Date().toISOString()
    if (versions.length && random.chance(0.3)) {
      return ['updateVersion', {
        id: random.pick(versions),
        collection: slug,
        versionData: { updatedAt: now, version: make(collection.flattenedFields, false) },
      }]
    }
    if (versions.length && random.chance(0.1)) {
      return ['deleteVersions', { collection: slug, where: { parent: { equals: id } } }]
    }
    return ['createVersion', {
      autosave: random.chance(0.3),
      collectionSlug: slug,
      createdAt: now,
      parent: id,
      publishedLocale: locales && random.chance(0.2) ? random.pick(locales) : undefined,
      snapshot: random.chance(0.1) ? true : undefined,
      updatedAt: now,
      versionData: { ...make(collection.flattenedFields, true), createdAt: now, updatedAt: now },
    }]
  }
  const hasRandomIds = typeof id === 'string' && generated.test(id)
  const picked = hasRandomIds ? [id] : known.filter(() => random.chance(0.3))
  switch (random.below(12)) {
    case 0:
      return ['deleteOne', { collection: slug, where: { id: { equals: id } } }]
    case 1:
      return ['deleteMany', { collection: slug, where: { id: { in: picked } } }]
    case 2:
    case 3:
      return ['updateMany', {
        collection: slug,
        data: { ...make(collection.flattenedFields, false), ...times() },
        sort: 'id',
        where: { id: { in: picked } },
      }]
    case 4:
      return ['upsert', {
        collection: slug,
        data: make(collection.flattenedFields, true),
        where: { id: { equals: id } },
      }]
    case 5: {
      const data: Record<string, any> = {}
      const hasLooseRelation = collection.flattenedFields.some(
        (field: any) => isRelation(field) && !field.hasMany && (Array.isArray(field.relationTo) || field.localized),
      )
      for (const field of collection.flattenedFields) {
        if (field.localized || field.virtual || random.chance(0.4)) {
          continue
        }
        if (field.type === 'number' && !field.hasMany && field.name !== 'id') {
          data[field.name] = { $inc: random.pick([1, -2, 0.5]) }
        } else if (isRelation(field) && field.hasMany) {
          data[field.name] = { [random.pick(hasLooseRelation ? ['$remove'] : ['$push', '$remove'])]: valueFor(random, field, ids) }
        } else if (field.type === 'array') {
          data[field.name] = {
            $push: rowsFor(random, () => make(field.flattenedFields, true)),
          }
        }
      }
      return ['updateOne', { id, collection: slug, data }]
    }
    default:
      return ['updateOne', {
        id,
        collection: slug,
        data: { ...make(collection.flattenedFields, false), ...times() },
      }]
  }
}

const query = async (adapter: any, connectionString: string, statements: string[]) => {
  const client = new adapter.pg.Client({ connectionString })
  await client.connect()
  for (const statement of statements) {
    await client.query(statement)
  }
  await client.end()
}

const start = async (adapter: any, payload: any) => {
  const url = new URL(adapter.poolOptions.connectionString)
  const name = url.pathname.slice(1)
  url.pathname = '/postgres'
  await query(adapter, url.href, [
    `DROP DATABASE IF EXISTS "${name}" WITH (FORCE)`,
    `CREATE DATABASE "${name}"`,
  ])
  await query(adapter, adapter.poolOptions.connectionString, ['CREATE EXTENSION postgis'])
  adapter.payload = payload
  adapter.push = true
  adapter.blocksAsJSON = Boolean(process.env.STORAGE_CHECK_BLOCKS_AS_JSON)
  await adapter.init()
  await adapter.connect()
  return adapter
}

const environment = { ...process.env }

for (const file of process.env.STORAGE_CHECK_CONFIGS!.split(',')) {
  test(file, { timeout: 600_000 }, async () => {
    Object.assign(process.env, environment)
    process.chdir(path.dirname(path.join(testDir, file)))
    const { default: exported } = await import(path.join(testDir, file))
    const config = await exported
    const report = (line: object) =>
      appendFileSync(process.env.STORAGE_CHECK_OUTPUT!, JSON.stringify({ file, ...line }) + '\n')
    if (!config?.db?.fromPayload) {
      return report({ skipped: 'it exports no config with a Postgres database' })
    }
    const payload: any = {
      blocks: Object.fromEntries((config.blocks ?? []).map((block: any) => [block.slug, block])),
      collections: Object.fromEntries(
        config.collections.map((collection: any) => [
          collection.slug,
          {
            config: collection,
            customIDType: collection.flattenedFields.find((field: any) => field.name === 'id')?.type,
          },
        ]),
      ),
      config,
      globals: { config: config.globals },
      logger: { debug: () => {}, error: () => {}, info: () => {}, warn: () => {} },
    }
    const factory = config.db.fromPayload(process.env.STORAGE_CHECK_OTHER_URL!)
    const theirs = await start(factory.init({ payload }), payload).catch((error) => {
      report({ skipped: error.message.split('\n')[0] })
    })
    if (!theirs) {
      return
    }
    const mine = await start(config.db.init({ payload }), payload)
    try {
      const { rows } = await theirs.pool.query(
        `SELECT tablename AS name FROM pg_tables WHERE schemaname = '${theirs.schemaName ?? 'public'}' AND tablename <> 'spatial_ref_sys' ORDER BY 1`,
      )
      const tables = rows.map(({ name }: any) => name)
      const locales = config.localization ? config.localization.localeCodes : []
      const random = generator(seed)
      const ids: Ids = new Map()
      const versionIds: Ids = new Map()
      const known = new Map<unknown, unknown>()
      let refused = 0
      for (let step = 0; step < steps; step++) {
        const [method, args] = operation(random, config, ids, versionIds)
        const text = JSON.stringify(args)
        const a = await attempt(theirs, method, JSON.parse(text))
        const b = await attempt(mine, method, translate(JSON.parse(text), known))
        await Promise.all([a.end(!a.error && !b.error), b.end(!a.error && !b.error)])
        const told = `step ${step} ${method} ${text}\n`
        const code = a.error?.cause?.code
        const isTheirFault =
          a.error instanceof TypeError ||
          code === syntaxError ||
          (code === notNullViolation && /^up(date|sert)/.test(method))
        const wrong = isTheirFault ? undefined :
          difference(describeError(a.error), describeError(b.error), 'error') ??
          (method !== 'deleteVersions' &&
            difference(
              byContent(comparable(a.result)),
              byContent(comparable(leavesOut(config, args) ? pickKnown(b.result, a.result) : b.result)),
              'result',
              locales,
            ))
        if (wrong) {
          throw new Error(`${wrong}\n${told}${show(a.result)}\n${show(b.result)}\n${a.error ?? ''}\n${a.error?.cause ?? ''}\n${b.error ?? ''}`)
        }
        if (a.error) {
          refused++
          await copySequences(theirs, mine)
        }
        const [left, right] = await Promise.all([rowsOf(theirs, tables), rowsOf(mine, tables)])
        for (const name of tables) {
          if (!isDeepStrictEqual(left[name], right[name])) {
            const only = (one: string[] = [], other: string[] = []) => one.filter((row) => !other.includes(row)).join('\n    ')
            throw new Error(
              `rows of ${name}\n  Payload\n    ${only(left[name], right[name])}\n  Cargohold\n    ${only(right[name], left[name])}\n${told}`,
            )
          }
        }
        if (a.error) {
          continue
        }
        const slug = args.collection ?? args.collectionSlug
        const list = method === 'createVersion' ? versionIds : ids
        if (method === 'create' || method === 'createVersion') {
          list.set(slug, [...(list.get(slug) ?? []), a.result.id])
          known.set(a.result.id, b.result.id)
        } else if (method.startsWith('delete')) {
          const every = { collection: slug, limit: 0, pagination: false, req: {} }
          const remaining = await theirs.find(every)
          keep(ids, slug, remaining.docs)
          if (theirs.payload.collections[slug].config.versions) {
            keep(versionIds, slug, (await theirs.findVersions(every)).docs)
          }
        }
      }
      expect(refused).toBeLessThan(steps / 2)
      report({ refused, writes: steps })
    } finally {
      await mine.destroy()
      await Promise.all([theirs.pool.end(), mine.pool.end()])
    }
  })
}
