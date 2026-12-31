import { sql } from '@payloadcms/db-postgres'
import { ValidationError } from 'payload'
import type { BasePayload, Payload, PayloadRequest } from 'payload'
import { databaseOf } from './db'
import { sleep } from './list'

type Id = number | string
type Options = Record<string, unknown>
type Entries = {
  find: (options: Options) => Promise<{ docs: { document?: string; id: Id }[] }>
  remove: (options: Options) => Promise<unknown>
}

const PATIENCE = 20_000

export async function noteLater(payload: BasePayload, name: string, req?: PayloadRequest): Promise<void> {
  let queued: { id: Id }
  try {
    queued = (await payload.jobs.queue({
      input: { name },
      overrideAccess: true,
      req,
      task: 'noteGood',
    })) as { id: Id }
  } catch (error) {
    if (error instanceof ValidationError && !(await req?.transactionID)) return
    throw error
  }
  void payload.jobs
    .run({ limit: 1, overrideAccess: true, where: { id: { equals: queued.id } } })
    .catch((error: unknown) => {
      payload.logger.warn({ error, id: queued.id, name }, 'The next run tries it again')
    })
}

export function afterCommit(req: PayloadRequest, work: () => void): void {
  const started = Date.now()
  const look = () => {
    if (req.transactionID && Date.now() - started < PATIENCE) {
      setTimeout(look, 20).unref?.()
      return
    }
    work()
  }
  setTimeout(look, 20).unref?.()
}

export function entries(payload: Payload): Entries {
  const local = payload as unknown as {
    delete: Entries['remove']
    find: Entries['find']
  }
  const asSystem = (options: Options) => ({ ...options, collection: 'audit-log', overrideAccess: true })
  return {
    find: (options) => local.find(asSystem(options)),
    remove: (options) => local.delete(asSystem(options)),
  }
}

const running = new Set<string>()

const refusalOf =
  (payload: BasePayload) =>
  (error: unknown, key: string): void =>
    payload.logger.warn({ error, key }, 'Not counted')

export function countOnce(payload: BasePayload, key: string, step = 1): boolean {
  if (running.has(key)) return false
  running.add(key)
  const refused = refusalOf(payload)
  const count = async () => {
    const { times = 0 } = (await payload.kv.get<{ times?: number }>(key)) ?? {}
    if (times >= 4) throw new Error('Too often', { cause: { times } })
    await payload.kv.set(key, { times: times + step })
  }
  void count()
    .catch((error: unknown) => refused(error, key))
    .finally(() => running.delete(key))
  return true
}

export async function countOf(payload: BasePayload, key: string): Promise<unknown> {
  while (running.has(key)) await sleep(5)
  return payload.kv.get(key)
}

const placeOf = (shelf: number, id: number) => (BigInt(shelf) * 1_000_000_000n + BigInt(id)).toString()

export const placesOf = (shelf: number, ids: number[]) =>
  Array.from(new Set(ids.map((id) => placeOf(shelf, id)))).sort((a, b) =>
    BigInt(a) < BigInt(b) ? -1 : BigInt(a) > BigInt(b) ? 1 : 0,
  )

export const holdAll = async (req: PayloadRequest, shelf: number, ids: number[]) => {
  const db = await databaseOf(req)
  for (const place of placesOf(shelf, ids)) {
    await db.execute(sql`SELECT pg_advisory_xact_lock(${place}::bigint)`)
  }
}
