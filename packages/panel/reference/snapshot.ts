import { existsSync } from 'node:fs'
import { cp, rm } from 'node:fs/promises'
import path from 'node:path'
import pg from 'pg'

const tables = `select format('%I.%I', n.nspname, c.relname) as name, format('seeded.t%s', c.oid) as copy
  from pg_class c join pg_namespace n on n.oid = c.relnamespace
  where c.relkind = 'r' and n.nspname !~ '^(pg_|information_schema$|seeded$)'
    and not exists (select from pg_depend d where d.objid = c.oid and d.deptype = 'e')`

const sequences = `select format('%I.%I', schemaname, sequencename) as name, last_value as value
  from pg_sequences where schemaname <> 'seeded'`

export const seedOnce = (folders: string[], seed: () => Promise<unknown>) => {
  const copyOf = (folder: string) => path.resolve('seeded', String(folders.indexOf(folder)))
  let restore: string | undefined

  return async () => {
    const client = new pg.Client(process.env.POSTGRES_URL)
    if (restore === undefined) {
      await seed()
      await client.connect()
      const all = (await client.query(tables)).rows as { copy: string; name: string }[]
      const used = (await client.query(sequences)).rows as { name: string; value: null | string }[]
      await client.query(
        ['create schema seeded', ...all.map(({ copy, name }) => `create table ${copy} as table ${name}`)].join(';'),
      )
      for (const folder of folders.filter(existsSync)) {
        await cp(folder, copyOf(folder), { recursive: true })
      }
      restore = [
        'begin; set local session_replication_role = replica',
        `truncate ${all.map(({ name }) => name).join()}`,
        ...all.map(({ copy, name }) => `insert into ${name} table ${copy}`),
        ...used.map(({ name, value }) => `select setval('${name}', ${value ?? 1}, ${value !== null})`),
        'commit',
      ].join(';')
    } else {
      await client.connect()
      await client.query(restore)
      for (const folder of folders.filter((folder) => existsSync(copyOf(folder)))) {
        await rm(folder, { force: true, recursive: true })
        await cp(copyOf(folder), folder, { recursive: true })
      }
    }
    await client.end()
  }
}
