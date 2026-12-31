import { sql } from '@payloadcms/db-postgres'
import type { BasePayload, Endpoint } from 'payload'
import { faultOf, logsFor, messagesOf } from '../lib/faults'

type Storage = {
  drizzle?: { execute: (query: unknown) => Promise<{ rows: { count: number }[] }> }
  tables?: Record<string, unknown>
}

const countRows = async (payload: BasePayload) => {
  const { drizzle, tables = {} } = payload.db as unknown as Storage
  const counts: Record<string, number> = {}
  const missing: string[] = []
  if (!drizzle) return { counts, missing }
  for (const { slug } of payload.config.collections) {
    if (!tables[slug]) {
      missing.push(slug)
      continue
    }
    const { rows } = await drizzle.execute(sql`SELECT count(*)::int AS count FROM ${sql.identifier(slug)}`)
    counts[slug] = rows[0].count
  }
  return { counts, missing }
}

export const health: Endpoint = {
  handler: async (req) => {
    const log = logsFor(req.payload)
    const { counts, missing } = await countRows(req.payload)
    log.info({ tables: Object.keys(counts).length }, 'counted')
    const last = await req.payload.kv.get<{ message: string }>('last-error')
    const checks = await req.payload.kv.get<{ count: number }>('checks')
    await req.payload.kv.set('checks', { count: (checks?.count ?? 0) + 1 })
    if (req.query.clear && (await req.payload.kv.has('last-error'))) {
      await req.payload.kv.delete('last-error')
    }
    return Response.json({ checks: checks?.count ?? null, counts, last, message: last?.message ?? 'none', missing })
  },
  method: 'get',
  path: '/health',
}

export const fault: Endpoint = {
  handler: async (req) => {
    try {
      await req.payload.db.drizzle.execute(sql`SELECT ${String(req.query.value)}::int AS value`)
    } catch (error) {
      logsFor(req.payload).warn({ code: faultOf(error)?.code }, 'failed')
      if (req.query.throw) throw error
      return Response.json({ code: faultOf(error)?.code ?? null, messages: messagesOf(error) })
    }
    return Response.json({ code: null })
  },
  method: 'get',
  path: '/fault',
}
