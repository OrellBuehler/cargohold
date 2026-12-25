import { SQL_ROWS, SQL_SCHEMA } from './sql.ts'
import { record, recording } from './transcript.ts'

let client: any

const connect = async () => {
  if (!client) {
    const { createRequire } = await import('node:module')
    const { Client } = createRequire(import.meta.url)('pg')
    client = new Client({ connectionString: process.env.POSTGRES_URL })
    await client.connect()
  }
  return client
}

export const recordSchema = async () => {
  if (recording && process.env.PAYLOAD_DATABASE === 'postgres') {
    const database = await connect()
    const schema: Record<string, unknown> = {}
    for (const [name, query] of Object.entries(SQL_SCHEMA)) {
      schema[name] = (await database.query(query)).rows
    }
    record('schema', {}, schema)
  }
}

export const recordRows = async () => {
  if (recording && process.env.PAYLOAD_DATABASE === 'postgres') {
    const database = await connect()
    const { rows: tables } = await database.query(SQL_ROWS)
    if (tables.length) {
      const union = tables
        .map(({ name, sort }: any) => {
          const table = `"${name.replaceAll('"', '""')}"`
          return `(select '${name.replaceAll("'", "''")}' as "table", to_jsonb(x) as "row" from ${table} x order by ${sort ? 'x."id"' : 'x.ctid'})`
        })
        .join(' union all ')
      const { rows } = await database.query(union)
      record('rows', {}, Object.fromEntries(
        [...Map.groupBy(rows, (row: any) => row.table)].map(([table, group]) => [
          table,
          group.map((row: any) => row.row),
        ]),
      ))
    }
  }
}
