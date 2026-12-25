import { createRequire } from 'node:module'
import path from 'node:path'

import { payloadDir } from '../../../compat/src/checkout.ts'
import { resetAnswers } from './drizzle.ts'
import { changeSnapshot, createRandom, randomSnapshot } from './random.ts'

const { Client } = createRequire(path.join(payloadDir, 'packages/db-postgres/package.json'))('pg')

const server = 'postgres://payload:payload@127.0.0.1:5433'
const database = 'cargohold_migrate_check'
const reset = 'drop schema if exists public cascade; create schema public; drop schema if exists custom cascade;'

const empty = (snapshot: any) => ({
  ...snapshot,
  enums: {},
  schemas: {},
  sequences: {},
  tables: {},
  views: {},
})

const plain = (snapshot: any) => {
  snapshot.sequences = {}
  for (const table of Object.values<any>(snapshot.tables)) {
    for (const column of Object.values<any>(table.columns)) {
      delete column.identity
      delete column.generated
    }
    for (const policy of Object.values<any>(table.policies)) {
      delete policy.using
      delete policy.withCheck
    }
    for (const unique of Object.values<any>(table.uniqueConstraints)) unique.nullsNotDistinct = false
    for (const [name, index] of Object.entries<any>(table.indexes)) {
      index.with = {}
      index.columns = index.columns.filter((column: any) => !column.isExpression)
      const isKnown = (column: any) => column.expression in table.columns
      if (!index.columns.every(isKnown)) delete table.indexes[name]
    }
    for (const [name, key] of Object.entries<any>(table.foreignKeys)) {
      if (!(`${key.schemaTo || 'public'}.${key.tableTo}` in snapshot.tables) || !(key.columnsFrom[0] in table.columns)) {
        delete table.foreignKeys[name]
      }
    }
  }
  return snapshot
}

const connect = async (name: string) => {
  const client = new Client({ connectionString: `${server}/${name}` })
  await client.connect()
  return client
}

export const createDatabase = async () => {
  const admin = await connect('payload')
  await admin.query(`drop database if exists ${database}`)
  await admin.query(`create database ${database}`)
  await admin.query(`alter database ${database} set search_path = public, extensions`)
  await admin.end()
  const client = await connect(database)
  await client.query(
    'create schema extensions; create extension postgis schema extensions; create extension vector schema extensions',
  )
  await client.end()
  return `${server}/${database}`
}

export const findPushCases = async (
  { generateMigration, pushSchema }: any,
  total: number,
  first: number,
  bases: any[],
) => {
  const url = await createDatabase()
  const client = await connect(database)
  const cases: string[] = []
  for (let seed = first; cases.length < total && (!bases.length || seed - first < bases.length); seed++) {
    const random = createRandom(seed)
    const base = bases[seed - first]
    const before = plain(base ?? randomSnapshot(random, 'before'))
    const [schema] = Object.keys(before.schemas)
    if (schema && !base) continue
    const after = plain(changeSnapshot(random, before, !base && random.chance(0.3)))
    before.views = after.views
    after.views = {}
    const { log } = console
    console.log = () => {}
    try {
      const setup: string[] = await generateMigration(empty(before), before)
      await client.query(reset)
      await client.query(setup.join('\n'))
      for (const { name } of Object.values<any>(before.tables)) {
        const insert = `insert into "${schema ?? 'public'}"."${name}" default values;`
        if (random.chance(0.5) && (await client.query(insert).catch(() => null))) setup.push(insert)
      }
      resetAnswers()
      const plan = await pushSchema(after, client, schema && [schema], undefined, undefined)
      const { statementsToExecute: statements, warnings } = plan
      cases.push(JSON.stringify({ after, seed, setup: setup.join('\n'), statements, warnings }))
    } catch (error) {
      if (base) log(seed, error)
    }
    console.log = log
  }
  await client.end()
  return { cases: `${cases.join('\n')}\n`, url }
}
