type Json = any

export const createRandom = (seed: number) => {
  let state = seed >>> 0
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0
    let value = Math.imul(state ^ (state >>> 15), 1 | state)
    value = (value + Math.imul(value ^ (value >>> 7), 61 | value)) ^ value
    return ((value ^ (value >>> 14)) >>> 0) / 4294967296
  }
  const below = (limit: number) => Math.floor(next() * limit)
  return {
    below,
    chance: (share: number) => next() < share,
    pick: <T>(list: T[]): T => list[below(list.length)]!,
  }
}

export type Random = ReturnType<typeof createRandom>

const tableNames = ['users', 'posts', 'posts_locales', 'posts_rels', '_posts_v', 'media', 'pages']
const columnNames = ['title', 'text', 'order', '_parent_id', 'count', 'status', 'created_at', 'meta']
const enumNames = ['enum_posts_status', '_locales', 'enum_pages_kind']
const values = ['draft', 'published', 'archived', 'en', 'de', "it's"]

const sequence = (random: Random, name: string, schema: string) => ({
  name,
  schema,
  increment: '1',
  startWith: random.pick(['1', '100']),
  minValue: '1',
  maxValue: random.pick(['2147483647', '1000']),
  cache: '1',
  cycle: random.chance(0.3),
})

const randomColumn = (random: Random, snapshot: Json, table: Json, name: string): Json => {
  const enums = Object.values<Json>(snapshot.enums)
  const isExtra = random.chance(0.05)
  if (enums.length && random.chance(0.3)) {
    const type = random.pick(enums)
    const isArray = random.chance(0.1)
    return {
      name,
      type: isArray ? `${type.name}[]` : type.name,
      typeSchema: type.schema,
      primaryKey: false,
      notNull: random.chance(0.4),
      ...(random.chance(0.4) && !isArray
        ? { default: `'${random.pick<string>(type.values).replace(/'/g, "''")}'` }
        : {}),
    }
  }
  const [type, defaults] = random.pick<[string, Json[]]>([
    ['varchar', ["'a'", "'it''s'"]],
    ['numeric', [0, 1, 1.5, -3]],
    ['boolean', [true, false]],
    ['integer', [1]],
    ['jsonb', [`'{"a":1}'::jsonb`]],
    ['timestamp(3) with time zone', ['now()', "'2024-01-01'"]],
    ['geometry(Point)', []],
    ['uuid', ['gen_random_uuid()']],
    ['varchar[]', ["'{}'"]],
    ['vector(3)', []],
  ])
  return {
    name,
    type,
    primaryKey: false,
    notNull: random.chance(0.4),
    ...(isExtra ? { generated: { as: random.pick(['1 + 1', '2']), type: 'stored' } } : {}),
    ...(type === 'integer' && random.chance(0.3)
      ? {
          identity: {
            type: random.pick(['always', 'byDefault']),
            ...sequence(random, `${table.name}_${name}_seq`, table.schema || 'public'),
          },
        }
      : defaults.length && random.chance(0.4)
        ? { default: random.pick(defaults) }
        : {}),
  }
}

const randomIndex = (random: Random, table: Json) => {
  const columns = Object.keys(table.columns)
  const on = random.pick(columns)
  const name = `${table.name}_${on}_idx`
  table.indexes[name] = {
    name,
    columns: [
      { expression: on, isExpression: false, asc: random.chance(0.8), nulls: 'last' },
      ...(random.chance(0.2)
        ? [{ expression: 'lower("title")', isExpression: true, asc: true, nulls: 'last' }]
        : []),
      ...(random.chance(0.2)
        ? [{ expression: random.pick(columns), isExpression: false, asc: false, nulls: 'first' }]
        : []),
      ...(random.chance(0.1)
        ? [{ expression: 'x', isExpression: false, asc: true, nulls: 'last', opclass: 'vector_l2_ops' }]
        : []),
    ],
    isUnique: random.chance(0.3),
    ...(random.chance(0.1) ? { where: '"count" > 1' } : {}),
    concurrently: random.chance(0.05),
    method: random.chance(0.9) ? 'btree' : 'gin',
    with: random.chance(0.1) ? { fillfactor: 70 } : {},
  }
}

const randomForeignKey = (random: Random, snapshot: Json, table: Json) => {
  const from = random.pick(Object.keys(table.columns))
  const to = random.pick(Object.values<Json>(snapshot.tables))
  const name = `${table.name}_${from}_${to.name}_id_fk`
  table.foreignKeys[name] = {
    name,
    tableFrom: table.name,
    tableTo: to.name,
    ...(to.schema ? { schemaTo: to.schema } : {}),
    columnsFrom: [from],
    columnsTo: ['id'],
    onDelete: random.pick(['cascade', 'set null']),
    onUpdate: 'no action',
  }
}

const extras: ((random: Random, table: Json) => void)[] = [
  (random, table) => {
    const columns = [random.pick(Object.keys(table.columns)), 'id']
    const name = `${table.name}_${columns.join('_')}_pk`
    table.compositePrimaryKeys = { [name]: { name, columns } }
  },
  (random, table) => {
    const column = random.pick(Object.keys(table.columns))
    const name = `${table.name}_${column}_unique`
    table.uniqueConstraints[name] = {
      name,
      nullsNotDistinct: random.chance(0.3),
      columns: [column],
    }
  },
  (random, table) => {
    const name = `${table.name}_check`
    table.checkConstraints[name] = { name, value: random.pick(['"count" > 1', '"count" > 2']) }
  },
  (random, table) => {
    const name = `${table.name}_policy`
    table.policies[name] = {
      name,
      as: 'PERMISSIVE',
      for: 'ALL',
      to: random.pick([['public'], ['editor', 'current_user']]),
      ...(random.chance(0.5) ? { using: 'true' } : {}),
      ...(random.chance(0.5) ? { withCheck: 'false' } : {}),
    }
  },
  (_, table) => {
    table.isRLSEnabled = !table.isRLSEnabled
  },
]

const randomTable = (random: Random, snapshot: Json, name: string) => {
  const schema = Object.keys(snapshot.schemas)[0] ?? ''
  const table: Json = {
    name,
    schema,
    columns: {
      id: { name: 'id', type: random.pick(['serial', 'uuid']), primaryKey: true, notNull: true },
    },
    indexes: {},
    foreignKeys: {},
    compositePrimaryKeys: {},
    uniqueConstraints: {},
    policies: {},
    checkConstraints: {},
    isRLSEnabled: false,
  }
  snapshot.tables[`${schema || 'public'}.${name}`] = table
  for (let left = random.below(5); left > 0; left--) {
    const column = random.pick(columnNames)
    table.columns[column] = randomColumn(random, snapshot, table, column)
  }
  for (let left = random.below(3); left > 0; left--) randomIndex(random, table)
  for (let left = random.below(2); left > 0; left--) randomForeignKey(random, snapshot, table)
}

const randomEnum = (random: Random, snapshot: Json) => {
  const name = random.pick(enumNames)
  const schema = Object.keys(snapshot.schemas)[0] ?? 'public'
  const start = random.below(3)
  snapshot.enums[`${schema}.${name}`] = {
    name,
    schema,
    values: values.slice(start, start + 1 + random.below(3)),
  }
}

export const randomSnapshot = (random: Random, id: string): Json => {
  const schemas = random.chance(0.1) ? { cms: 'cms' } : {}
  const snapshot: Json = {
    version: '7',
    dialect: 'postgresql',
    tables: {},
    enums: {},
    schemas,
    sequences: {},
    roles: {},
    policies: {},
    views: {},
    _meta: { columns: {}, schemas: {}, tables: {} },
    id,
    prevId: '',
  }
  for (let left = random.below(3); left > 0; left--) randomEnum(random, snapshot)
  for (let left = 1 + random.below(4); left > 0; left--) {
    randomTable(random, snapshot, random.pick(tableNames))
  }
  return snapshot
}

const removeOne = (random: Random, entries: Json) => {
  const keys = Object.keys(entries).filter((key) => key !== 'id')
  if (keys.length) delete entries[random.pick(keys)]
}

const removeEnum = (random: Random, snapshot: Json) => {
  const keys = Object.keys(snapshot.enums)
  if (!keys.length) return
  const key = random.pick(keys)
  const { name } = snapshot.enums[key]
  for (const table of Object.values<Json>(snapshot.tables)) {
    for (const [column, { type }] of Object.entries<Json>(table.columns)) {
      if (type.replace('[]', '') === name) delete table.columns[column]
    }
  }
  delete snapshot.enums[key]
}

export const changeSnapshot = (random: Random, before: Json, withExtras: boolean): Json => {
  const snapshot = structuredClone(before)
  snapshot.id = 'after'
  snapshot.prevId = before.id
  for (let left = 1 + random.below(5); left > 0; left--) {
    const tables = Object.values<Json>(snapshot.tables)
    const table = tables.length ? random.pick(tables) : undefined
    const change = random.below(withExtras ? 13 : 10)
    if (change === 0) randomTable(random, snapshot, random.pick(tableNames))
    else if (change === 1) removeOne(random, snapshot.tables)
    else if (change === 2) randomEnum(random, snapshot)
    else if (change === 3) removeEnum(random, snapshot)
    else if (!table) continue
    else if (change < 6) {
      const column = random.pick(columnNames)
      const previous = table.columns[column]
      const next = randomColumn(random, snapshot, table, column)
      table.columns[column] =
        previous && random.chance(0.5)
          ? { ...previous, notNull: next.notNull, ...(random.chance(0.5) ? { default: undefined } : {}) }
          : next
    } else if (change === 6) removeOne(random, table.columns)
    else if (change === 7) randomIndex(random, table)
    else if (change === 8) removeOne(random, table.indexes)
    else if (change === 9) {
      if (random.chance(0.5)) randomForeignKey(random, snapshot, table)
      else removeOne(random, table.foreignKeys)
    } else random.pick(extras)(random, table)
  }
  if (withExtras && random.chance(0.2)) {
    snapshot.sequences['public.counter'] = sequence(random, 'counter', 'public')
  }
  if (withExtras && random.chance(0.2)) {
    snapshot.views['public.latest'] = {
      name: 'latest',
      schema: 'public',
      columns: {},
      definition: 'select 1',
      materialized: random.chance(0.5),
      ...(random.chance(0.5) ? { with: { securityBarrier: true, fillfactor: 1 } } : {}),
      isExisting: random.chance(0.2),
    }
  }
  return JSON.parse(JSON.stringify(snapshot))
}
