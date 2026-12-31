import type { Endpoint } from 'payload'
import { commitTransaction, initTransaction, killTransaction } from 'payload'
import { afterCommit, countOf, countOnce, entries, holdAll, noteLater, placesOf } from '../lib/later'

export const noteAll: Endpoint = {
  handler: async (req) => {
    const { fail, names = [] } = (await req.json?.()) as { fail?: boolean; names?: string[] }
    const isOwn = await initTransaction(req)
    await holdAll(req, 7, names.map((name) => name.length))
    for (const name of names) {
      afterCommit(req, () => {
        void noteLater(req.payload, name)
      })
    }
    await noteLater(req.payload, 'inside', req)
    if (fail) await killTransaction(req)
    else if (isOwn) await commitTransaction(req)
    return Response.json({ isOpen: Boolean(req.transactionID), isOwn, places: placesOf(7, [30, 4, 4, 12]) })
  },
  method: 'post',
  path: '/note-all',
}

export const notes: Endpoint = {
  handler: async (req) => {
    const own = entries(req.payload)
    const where = { action: { equals: 'noted' } }
    const { docs } = await own.find({ limit: 20, sort: 'document', where })
    if (req.query.clear) {
      for (const { id } of docs) await own.remove({ id })
    }
    const { docs: left } = await own.find({ limit: 1, where })
    return Response.json({ left: left.length, names: docs.map(({ document }) => document) })
  },
  method: 'get',
  path: '/notes',
}

const dayOf = (from = new Date(0)) => from.toISOString()

export const counts: Endpoint = {
  handler: async (req) => {
    const { from, kind = 'plain', name = 'none', step } = (await req.json?.()) as {
      from?: string
      kind?: null | string
      name?: string
      step?: number
    }
    const started = [1, 2].map(() => countOnce(req.payload, `${kind}/${name}`, step))
    const value = await countOf(req.payload, `${kind}/${name}`)
    return Response.json({ day: dayOf(from ? new Date(from) : undefined), kind, started, value })
  },
  method: 'post',
  path: '/counts',
}

export const raw: Endpoint = {
  handler: async (req) => {
    const { pool } = req.payload.db as unknown as {
      pool: { query: (text: string, values?: unknown[]) => Promise<{ rowCount: number; rows: Record<string, unknown>[] }> }
    }
    const { rowCount, rows } = await pool.query('SELECT "name", "stock" FROM "goods" WHERE "id" = ANY($1::int[]) ORDER BY "id"', [
      String(req.query.ids).split(',').map(Number),
    ])
    const url = new URL(req.url!)
    url.searchParams.delete('ids')
    try {
      await pool.query('INSERT INTO "numbers" ("key", "value") VALUES ($1, 1), ($1, 2)', ['twice'])
    } catch (error) {
      const { code, constraint } = error as { code?: string; constraint?: string }
      return Response.json({ code, constraint, path: `${url.pathname}${url.search}`, rowCount, rows })
    }
    return Response.json({ rows })
  },
  method: 'get',
  path: '/raw',
}
