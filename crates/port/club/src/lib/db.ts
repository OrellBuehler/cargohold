import { sql } from '@payloadcms/db-postgres'
import type { PayloadRequest } from 'payload'

type Answer = { rowCount?: null | number; rows?: Record<string, unknown>[] }
type Database = { execute: (query: ReturnType<typeof sql>) => Promise<Answer> }
type Storage = { drizzle: Database; sessions?: Record<string, { db: Database } | undefined> }

const storageOf = (req: PayloadRequest) => req.payload.db as unknown as Storage

export const sessionOf = (req: PayloadRequest, id: number | string) =>
  storageOf(req).sessions?.[String(id)]

const ownSessionOf = async (req: PayloadRequest) => {
  const id = await req.transactionID
  return id == null ? undefined : sessionOf(req, id)
}

export const lockedDatabase = async (req: PayloadRequest): Promise<Database> => {
  const session = await ownSessionOf(req)
  if (!session) throw new Error('Stock only changes in a transaction')
  return session.db
}

export const databaseOf = async (req: PayloadRequest): Promise<Database> => {
  const session = await ownSessionOf(req)
  return session?.db ?? storageOf(req).drizzle
}

export const nextNumber = async (req: PayloadRequest, key: string) => {
  const result = await storageOf(req).drizzle.execute(sql`
    INSERT INTO "numbers" ("key", "value") VALUES (${key}, 1)
    ON CONFLICT ("key") DO UPDATE SET "value" = "numbers"."value" + 1
    RETURNING "value"`)
  return Number(result.rows?.[0]?.value)
}
