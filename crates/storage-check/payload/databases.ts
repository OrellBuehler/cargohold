import { rm } from 'node:fs/promises'

type Rows = { name: string; row: any }[]

type Database = {
  close: (adapter: any) => Promise<void>
  copySequences: (from: any, to: any) => Promise<void>
  empty: (adapter: any) => Promise<void>
  isMissingValue: (error: any) => boolean
  isTheirFault: (error: any) => boolean
  indexes?: (adapter: any) => Promise<Record<string, unknown>>
  rows: (adapter: any, tables: string[]) => Promise<Rows>
  tables: (adapter: any) => Promise<string[]>
}

const query = async (adapter: any, connectionString: string, statements: string[]) => {
  const client = new adapter.pg.Client({ connectionString })
  await client.connect()
  for (const statement of statements) {
    await client.query(statement)
  }
  await client.end()
}

const schemaOf = (adapter: any) => adapter.schemaName ?? 'public'

const postgres: Database = {
  close: (adapter) => adapter.pool.end(),
  copySequences: async (from, to) => {
    const schema = schemaOf(from)
    const { rows } = await from.pool.query(
      `SELECT sequencename AS name, last_value AS value FROM pg_sequences WHERE schemaname = '${schema}'`,
    )
    for (const { name, value } of rows) {
      await to.pool.query(`SELECT setval('"${schema}"."${name}"', $1, $2)`, [
        value ?? 1,
        value !== null,
      ])
    }
  },
  empty: async (adapter) => {
    const url = new URL(adapter.poolOptions.connectionString)
    const name = url.pathname.slice(1)
    url.pathname = '/postgres'
    await query(adapter, url.href, [
      `DROP DATABASE IF EXISTS "${name}" WITH (FORCE)`,
      `CREATE DATABASE "${name}"`,
    ])
    await query(adapter, adapter.poolOptions.connectionString, ['CREATE EXTENSION postgis'])
  },
  isMissingValue: ({ code }) => code === '23502',
  isTheirFault: ({ code }) => code === '42601',
  rows: async (adapter, tables) => {
    const selects = tables.map(
      (name) =>
        `SELECT '${name}' AS name, to_jsonb(t) AS row FROM "${schemaOf(adapter)}"."${name}" t`,
    )
    return (await adapter.pool.query(selects.join(' UNION ALL '))).rows
  },
  tables: async (adapter) => {
    const { rows } = await adapter.pool.query(
      `SELECT tablename AS name FROM pg_tables WHERE schemaname = '${schemaOf(adapter)}' AND tablename <> 'spatial_ref_sys' ORDER BY 1`,
    )
    return rows.map(({ name }: any) => name)
  },
}

const parsed = (value: unknown) => {
  if (typeof value !== 'string' || !/^[[{]/.test(value)) {
    return value
  }
  try {
    return JSON.parse(value)
  } catch {
    return value
  }
}

const sqlite: Database = {
  close: async (adapter) => adapter.client.close(),
  copySequences: async () => {},
  empty: async (adapter) => {
    const file = adapter.clientConfig.url.replace(/^file:/, '')
    for (const suffix of ['', '-shm', '-wal']) {
      await rm(file + suffix, { force: true })
    }
  },
  isMissingValue: ({ message }) => /NOT NULL constraint failed/.test(message),
  isTheirFault: ({ message }) => /syntax error|no such column/.test(message),
  rows: async (adapter, tables) => {
    const results = await adapter.client.batch(
      tables.map((name) => `SELECT * FROM "${name}"`),
      'read',
    )
    return results.flatMap(({ rows }: any, index: number) =>
      rows.map((row: any) => ({
        name: tables[index],
        row: Object.fromEntries(Object.entries(row).map(([key, value]) => [key, parsed(value)])),
      })),
    )
  },
  tables: async (adapter) => {
    const { rows } = await adapter.client.execute(
      `SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite%' ORDER BY 1`,
    )
    return rows.map(({ name }: any) => name)
  },
}

const typed = (value: any): any => {
  if (Array.isArray(value)) {
    return value.map(typed)
  }
  if (value instanceof Date) {
    return { date: value.toISOString() }
  }
  if (value?._bsontype) {
    return { [value._bsontype]: typed(value.toJSON()) }
  }
  if (!value || typeof value !== 'object') {
    return value
  }
  // MongoDB compares whole relations, so only there the order of the keys counts
  const keys = 'relationTo' in value ? Object.keys(value) : Object.keys(value).sort()
  return Object.fromEntries(keys.map((key) => [key, typed(value[key])]))
}

const isObject = (value: any) => value && typeof value === 'object' && !Array.isArray(value)

const withoutEmpty = (value: any): any =>
  isObject(value)
    ? Object.fromEntries(
        Object.entries(value)
          .map(([key, item]) => [key, withoutEmpty(item)])
          .filter(([, item]) => !isObject(item) || Object.keys(item).length),
      )
    : value

// Mongoose drops the empty objects of blocks and translated values
const withoutDropped = (value: any, locales: string[]): any => {
  if (Array.isArray(value)) {
    return value.map((item) => withoutDropped(item, locales))
  }
  if (!isObject(value)) {
    return value
  }
  const keys = Object.keys(value)
  const isMinimized =
    'blockType' in value || (keys.length && keys.every((key) => locales.includes(key)))
  return Object.fromEntries(
    Object.entries(isMinimized ? withoutEmpty(value) : value).map(([key, item]) => [
      key,
      withoutDropped(item, locales),
    ]),
  )
}

const mongodb: Database = {
  close: (adapter) => adapter.connection.close(),
  copySequences: async () => {},
  empty: async () => {},
  indexes: async (adapter) => {
    const found: Record<string, unknown> = {}
    for (const name of await mongodb.tables(adapter)) {
      const indexes = await adapter.connection.db.collection(name).indexes()
      // Payload loses globals and collections without indexes when it drops the database
      if (name !== 'globals' && indexes.length > 1) {
        found[name] = Object.fromEntries(
          indexes.map(({ background: _, name, v: __, ...index }: any) => [name, JSON.stringify(index)]),
        )
      }
    }
    return found
  },
  isMissingValue: () => false,
  isTheirFault: ({ message }) => /Can't extract geo keys/.test(message),
  rows: async (adapter, tables) => {
    const { localization } = adapter.payload.config
    const locales = localization ? localization.localeCodes : []
    const rows = tables.map(async (name) => {
      const found = adapter.connection.db.collection(name).find({}, { promoteValues: false })
      return (await found.toArray()).map((row: any) => ({ name, row: withoutDropped(typed(row), locales) }))
    })
    return (await Promise.all(rows)).flat()
  },
  tables: async (adapter) => {
    const found = await adapter.connection.db.listCollections().toArray()
    return found.map(({ name }: any) => name).sort()
  },
}

const databases: Record<string, Database> = { mongoose: mongodb, sqlite }

export const databaseOf = ({ name }: { name: string }) => databases[name] ?? postgres
