import { sql } from '@payloadcms/db-postgres'
import type { Endpoint } from 'payload'
import { databaseOf } from '../lib/db'

type Shelf = { id: number; parent: null | number }
type Item = { id: number; shelf: null | number }

const RESERVED = { Birnen: 1, Kiwi: 2 }
const NOTHING = '0'

const isOneOf = (names: string[]) =>
  names.length
    ? sql`g."name" IN (${sql.join(
        names.map((name) => sql`${name}`),
        sql`, `,
      )})`
    : sql`false`

const isReserved = isOneOf(Object.keys(RESERVED))
const isGone = isOneOf([])
const free = sql`CASE WHEN ${isReserved} THEN ${sql.raw(NOTHING)} ELSE g."stock" END`

export const freeGoods: Endpoint = {
  handler: async (req) => {
    const db = await databaseOf(req)
    const { rows } = await db.execute(
      sql`SELECT g."id", ${free} AS free, ${isGone} AS gone FROM "goods" g WHERE g."id" > ${Number(req.query.after ?? 0)} ORDER BY g."id"`,
    )
    return Response.json(rows)
  },
  method: 'get',
  path: '/free',
}

const below = (shelves: Shelf[], first: number): Set<number> => {
  const found = new Set([first])
  let before = 0
  while (found.size > before) {
    before = found.size
    for (const { id, parent } of shelves) if (parent && found.has(parent)) found.add(id)
  }
  return found
}

const itemsOn = (first: null | number, items: Item[], shelves: Shelf[]) => {
  const allowed = first === null ? null : below(shelves, first)
  return items.filter(({ shelf }) => allowed === null || (shelf !== null && allowed.has(shelf)))
}

export const shelfItems: Endpoint = {
  handler: async (req) => {
    const { firsts, items, shelves } = (await req.json?.()) as {
      firsts: (null | number)[]
      items: Item[]
      shelves: Shelf[]
    }
    return Response.json(firsts.map((first) => itemsOn(first, items, shelves).map(({ id }) => id)))
  },
  method: 'post',
  path: '/on-shelves',
}
