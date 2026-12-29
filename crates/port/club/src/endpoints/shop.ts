import path from 'node:path'
import { sql } from '@payloadcms/db-postgres'
import type { Endpoint, PayloadRequest } from 'payload'
import { databaseOf } from '../lib/db'

export const byTeam: Endpoint = {
  handler: async (req) => {
    const db = await databaseOf(req)
    const parts = [sql`o."title" IS NOT NULL`]
    if (req.query.team) parts.push(sql`t."name" = ${req.query.team}`)
    const ids = String(req.query.ids ?? '').split(',').filter(Boolean).map(Number)
    if (ids.length) parts.push(sql`o."id" IN ${ids}`)
    const result = await db.execute(sql`
      SELECT t."name", COUNT(o."id")::int AS count, SUM(o."left") AS "left", MAX(o."title") AS last
      FROM "orders" o LEFT JOIN "teams" t ON o."team_id" = t."id"
      WHERE ${sql.join(parts, sql` AND `)}
      GROUP BY t."id" ORDER BY LOWER(t."name") LIMIT ${Number(req.query.limit ?? 10)}`)
    return Response.json({ count: result.rowCount, docs: result.rows ?? [] })
  },
  method: 'get',
  path: '/by-team',
}

export const types: Endpoint = {
  handler: async (req) => {
    const { rows } = await req.payload.db.drizzle.execute(sql`
      SELECT 1 AS int, 2::bigint AS big, 1.50::numeric AS numeric, 0.1::float8 AS double, 'a' AS text,
        true AS bool, null AS nothing, '{"a":[1,null]}'::jsonb AS json, '[1]'::json AS list,
        '2026-01-02T03:04:05.678Z'::timestamptz AS at, '{1,2}'::int[] AS ints, '{a,b}'::text[] AS texts,
        '7f1c6f2e-0a3c-4b5e-9d55-0d2f3c1b2a19'::uuid AS uuid, 1 AS same, 2 AS same`)
    const [first] = rows
    return Response.json({
      first,
      keys: Object.keys(first),
      kinds: Object.entries(first).map(([key, value]) => `${key}: ${typeof value}`),
      sum: first.int + first.big,
    })
  },
  method: 'get',
  path: '/types',
}

const values = (req: PayloadRequest): Record<string, unknown> => ({
  bool: true,
  missing: req.query.missing,
  number: 1.5,
  nothing: null,
  text: `it's ${req.query.name}`,
})

export const details: Endpoint = {
  handler: async (req) => {
    const { bool, nothing, number, text } = values(req)
    const { rows } = await req.payload.db.drizzle.execute(sql`
      SELECT ${bool}::bool AS bool, ${number}::numeric AS number, ${text}::text AS text,
        ${nothing}::text AS nothing, ${sql.identifier('g')}."name", ${sql.raw('1 + 1')} AS two
      FROM "goods" g ORDER BY g."id"`)
    const added = await req.payload.db.drizzle.execute(
      sql`INSERT INTO "numbers" ("key", "value") VALUES (${`key:${req.query.name}`}, 5) ON CONFLICT DO NOTHING`,
    )
    const changed = await req.payload.db.drizzle.execute(
      sql`UPDATE "numbers" SET "value" = "value" + ${2} WHERE "key" LIKE ${'key:%'}`,
    )
    return Response.json({ added: added.rowCount, changed: changed.rowCount, rows })
  },
  method: 'get',
  path: '/details',
}

const query = (kind: unknown) => {
  if (kind === 'unique') return sql`INSERT INTO "numbers" ("key", "value") VALUES ('orders', ${7})`
  if (kind === 'empty') return sql`INSERT INTO "numbers" ("key", "value") VALUES (${null}, 1)`
  if (kind === 'column') return sql`SELECT "nope" FROM "numbers"`
  if (kind === 'type') return sql`SELECT ${'abc'}::int`
  return sql`SELEC ${1}, ${'b'}`
}

const answer = (error: unknown) => {
  if (!error || typeof error !== 'object') return Response.json('not an object')
  const { cause, code, message, name } = error as Record<string, any>
  const parts = { code: cause?.code, constraint: cause?.constraint, detail: cause?.detail, message: cause?.message, table: cause?.table }
  return Response.json({ code, hasCode: 'code' in error, message, name, parts }, { status: 409 })
}

export const errors: Endpoint = {
  handler: async (req) => {
    try {
      await req.payload.db.drizzle.execute(query(req.query.kind))
    } catch (error) {
      if ((error as { cause?: { code?: string } }).cause?.code === '23505') {
        req.payload.logger.info('taken')
      }
      return answer(error)
    }
    return Response.json({ ok: true })
  },
  method: 'get',
  path: '/errors',
}

export const refused: Endpoint = {
  handler: async (req) => {
    if (req.query.kind === 'create') {
      try {
        await req.payload.create({ collection: 'numbers', data: { key: 'orders', value: 1 } })
      } catch (error) {
        return answer(error)
      }
    }
    await req.payload.db.drizzle.execute(query(req.query.kind))
    return Response.json({ ok: true })
  },
  method: 'get',
  path: '/refused',
}

const linkOf = (value: unknown) => {
  if (typeof value !== 'string') return null
  try {
    return new URL(value)
  } catch {
    return null
  }
}

export const extremes: Endpoint = {
  handler: async (req) => {
    const { docs } = await req.payload.find({ collection: 'goods', sort: 'id' })
    return Response.json(
      docs.map(({ link, name }) => {
        const url = linkOf(link)
        if (!url) return { name }
        const file = path.basename(url.pathname)
        return {
          file,
          host: url.hostname,
          isSafe: Number.isSafeInteger(Number(url.port)),
          name: name.toLocaleLowerCase('de-CH'),
          page: url.searchParams.has('page') ? url.searchParams.get('page') : 'none',
          text: decodeURIComponent(file),
          type: path.extname(file),
        }
      }),
    )
  },
  method: 'get',
  path: '/links',
}

export const countReads: Endpoint = {
  handler: async (req) => {
    const populate = { goods: { stock: true }, teams: { name: true } }
    const first = await req.payload.find({ collection: 'orders', depth: 1, limit: 2, populate, req, sort: 'id' })
    const second = await req.payload.find({ collection: 'orders', limit: 1, req, sort: '-id' })
    return Response.json({
      context: Object.fromEntries(['read', 'create'].map((name) => [name, req.context[`count:${name}`] ?? null])),
      first: first.docs,
      old: req.context.old,
      second: second.docs.map((doc) => doc.seen),
    })
  },
  method: 'get',
  path: '/reads',
}

export const draftOnly: Endpoint = {
  handler: async (req) => {
    const id = Number(req.routeParams?.id)
    const doc = await req.payload.update({ collection: 'orders', data: { title: 'Changed' }, id, req })
    const published = await req.payload.findByID({ collection: 'orders', id })
    const newest = await req.payload.findByID({ collection: 'orders', draft: true, id })
    return Response.json({ newest: newest.title, published: published.title, title: doc.title })
  },
  method: 'post',
  path: '/:id/rename',
}
