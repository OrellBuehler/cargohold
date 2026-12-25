import { readdir, readFile } from 'node:fs/promises'
import path from 'node:path'

import { payloadDir } from '../../../compat/src/checkout.ts'
import type { Random } from './random.ts'

type Json = any

const source = 'packages/drizzle/src/migrations/rowIDs/buildMigration.ts'

const toVersion3 = (random: Random, after: Json, idType: string) => {
  const before = structuredClone(after)
  const converted = new Map<string, string>()
  for (const [key, table] of Object.entries<Json>(before.tables)) {
    const { _uuid: uuid, id } = table.columns
    if (!uuid || !id || random.chance(0.05)) continue
    if (idType !== 'number') {
      after.tables[key].columns.id = {
        name: 'id',
        type: 'uuid',
        primaryKey: true,
        notNull: true,
        ...(idType === 'uuid' ? { default: 'gen_random_uuid()' } : {}),
      }
    }
    converted.set(key, uuid.type)
    table.columns.id = { ...uuid, name: 'id', notNull: true, primaryKey: true }
    delete table.columns._uuid
    for (const [name, index] of Object.entries<Json>(table.indexes)) {
      if (!index.columns.some((column: Json) => column.expression === '_uuid')) continue
      delete table.indexes[name]
      if (random.chance(0.2)) {
        table.indexes[name] = {
          ...index,
          columns: [{ ...index.columns[0], expression: '_order' }],
          isUnique: false,
        }
      }
    }
    if (random.chance(0.1)) table.columns._locale = structuredClone(table.columns._order)
    if (random.chance(0.005)) table.columns.id.type = 'numeric'
  }
  for (const snapshot of [before, after]) {
    for (const table of Object.values<Json>(snapshot.tables)) {
      for (const { columnsFrom, schemaTo, tableTo } of Object.values<Json>(table.foreignKeys)) {
        const type = converted.get(`${schemaTo || 'public'}.${tableTo}`)
        if (!type) continue
        if (snapshot === before) table.columns[columnsFrom[0]].type = type
        else if (idType !== 'number') table.columns[columnsFrom[0]].type = 'uuid'
      }
    }
  }
  const keys = Object.keys(before.tables)
  if (random.chance(0.1)) delete after.tables[random.pick(keys)]
  if (random.chance(0.1) && converted.size) {
    const table = before.tables[random.pick([...converted.keys()])]
    table.uniqueConstraints.own = { name: 'own', nullsNotDistinct: false, columns: ['_order'] }
  }
  if (random.chance(0.3) && converted.size) {
    const children = keys.filter((key) => !converted.has(key) && before.tables[key].columns._parent_id)
    const isChained = children.length > 0 && random.chance(0.3)
    const target = random.pick(isChained ? children : [...converted.keys()])
    const isElsewhere = random.chance(0.3)
    const key = isElsewhere ? 'other.references' : random.pick(keys)
    const columnTo = isChained || random.chance(0.1) ? '_parent_id' : 'id'
    if (isElsewhere) {
      const id = { name: 'id', type: 'integer', primaryKey: true, notNull: true }
      for (const snapshot of [before, after]) {
        snapshot.schemas.other = 'other'
        snapshot.tables[key] = {
          name: 'references',
          schema: 'other',
          columns: { id: { ...id } },
          indexes: {},
          foreignKeys: {},
          compositePrimaryKeys: {},
          uniqueConstraints: {},
          policies: {},
          checkConstraints: {},
          isRLSEnabled: false,
        }
      }
    }
    before.tables[key].columns.extra = { name: 'extra', type: 'varchar', primaryKey: false, notNull: false }
    before.tables[key].foreignKeys.extra_fk = {
      name: 'extra_fk',
      tableFrom: before.tables[key].name,
      tableTo: before.tables[target].name,
      columnsFrom: ['extra'],
      columnsTo: [columnTo],
      onDelete: 'cascade',
      onUpdate: 'no action',
    }
  }
  return before
}

export const findRowIdCases = async (
  random: (seed: number) => Random,
  bases: Json[],
  generateMigration: Json,
) => {
  const { buildRowIDMigration } = await import(path.join(payloadDir, source))
  const cases: string[] = []
  for (const [seed, base] of bases.entries()) {
    const numbers = random(seed)
    const idType = numbers.pick(['number', 'number', 'uuid', 'uuidv7'])
    const after = structuredClone(base)
    const before = toVersion3(numbers, after, idType)
    const result = await buildRowIDMigration({
      adapter: { idType },
      after,
      before,
      generateMigration,
    }).catch((error: Error) => ({ error: error.message }))
    cases.push(JSON.stringify({ after, before, idType, seed, ...result }))
  }
  return `${cases.join('\n')}\n`
}

export const findVersion3Case = async (generateMigration: Json) => {
  const { buildRowIDMigration } = await import(path.join(payloadDir, source))
  const saved = path.join(payloadDir, '.storage-check/schemas/database__row-id-migration__config.json')
  const after = JSON.parse(await readFile(saved, 'utf8')).snapshot
  const [schema] = Object.keys(after.schemas)
  const folder = path.join(
    payloadDir,
    'test/database/row-id-migration/migrations',
    schema ? 'postgres-custom-schema' : 'postgres',
  )
  const [name] = (await readdir(folder)).filter((file) => file.endsWith('.json'))
  const before = JSON.parse(await readFile(path.join(folder, name), 'utf8'))
  const migration = await readFile(path.join(folder, name.replace('.json', '.ts')), 'utf8')
  const create = schema ? `create schema "${schema}";` : ''
  const setup = create + migration.split('sql`')[1].split('`)')[0]
  const result = await buildRowIDMigration({
    adapter: { idType: 'serial' },
    after,
    before,
    generateMigration,
  })
  return `${JSON.stringify({ after, before, idType: 'serial', seed: 'version 3', setup, ...result })}\n`
}
