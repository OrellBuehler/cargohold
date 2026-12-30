import { sql } from '@payloadcms/db-postgres'
import { APIError, commitTransaction, initTransaction, killTransaction } from 'payload'
import type { PayloadRequest } from 'payload'
import { sessionOf } from './db'

export const keyOf = (name: string) => {
  let key = 0xcbf29ce484222325n
  for (const letter of name) {
    key = BigInt.asUintN(64, (key ^ BigInt(letter.codePointAt(0) ?? 0)) * 0x100000001b3n)
  }
  return BigInt.asIntN(64, key)
}

const claim = async (req: PayloadRequest, id: number | string, names: string[]) => {
  const session = sessionOf(req, id)
  if (!session) throw new APIError('Nothing is open', 500)
  for (const name of [...names].sort()) {
    await session.db.execute(sql`SELECT pg_advisory_xact_lock(${keyOf(name).toString()}::bigint)`)
  }
}

export async function claiming<T>(req: PayloadRequest, names: string[], work: () => Promise<T>): Promise<T> {
  const outer = await req.transactionID
  if (outer) {
    await claim(req, outer, names)
    return work()
  }
  const { db, logger } = req.payload
  const own = await db.beginTransaction()
  if (!own) throw new APIError('No transactions', 500)
  req.transactionID = own
  try {
    await claim(req, own, names)
    const result = await work()
    await db.commitTransaction(own)
    return result
  } catch (error) {
    logger.info(`Gave back ${names.join(', ')}`)
    await db.rollbackTransaction(own)
    throw error
  } finally {
    if (req.transactionID === own) delete req.transactionID
  }
}

export async function together<T>(req: PayloadRequest, work: () => Promise<T>) {
  const isOwn = await initTransaction(req)
  try {
    const result = await work()
    if (isOwn) await commitTransaction(req)
    return { isOwn, result }
  } catch (error) {
    if (isOwn) await killTransaction(req)
    throw error
  }
}
