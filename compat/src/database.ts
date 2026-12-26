import { SQL } from 'bun'
import { Database } from 'bun:sqlite'
import { rm } from 'node:fs/promises'

const postgresURL = process.env.POSTGRES_URL ?? 'postgres://payload:payload@127.0.0.1:5433/payload'
const mongoURL =
  process.env.MONGODB_URL ??
  'mongodb://payload:payload@127.0.0.1:27018/payload?authSource=admin&directConnection=true&replicaSet=rs0'

const withDatabase = (url: string, name: string) => {
  const changed = new URL(url)
  changed.pathname = `/${name}`
  return changed.href
}

export const createDatabase = async (
  database: string,
  name: string,
  folder: string,
): Promise<Record<string, string>> => {
  if (database === 'postgres') {
    const sql = new SQL(postgresURL, { max: 1 })
    try {
      await sql.unsafe(`DROP DATABASE IF EXISTS "${name}" WITH (FORCE)`)
      await sql.unsafe(`CREATE DATABASE "${name}"`)
    } finally {
      await sql.close()
    }
    return { POSTGRES_URL: withDatabase(postgresURL, name) }
  }
  if (database === 'sqlite') {
    return { SQLITE_URL: `file:${folder}/${name}.db` }
  }
  if (database === 'mongodb') {
    return { MONGODB_URL: withDatabase(mongoURL, name) }
  }
  throw new Error(`Unknown database: ${database}`)
}

export const copySQLite = async (from: string, to: string) => {
  const [source, target] = [from, to].map((url) => url.replace('file:', '')) as [string, string]
  await Promise.all(['', '-wal', '-shm'].map((ending) => rm(`${target}${ending}`, { force: true })))
  using database = new Database(source)
  database.run('VACUUM INTO ?', [target])
}
