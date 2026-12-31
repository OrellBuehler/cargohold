import { sql } from '@payloadcms/db-postgres'
import { ValidationError } from 'payload'
import type { BasePayload, CollectionBeforeValidateHook, Endpoint, PayloadRequest, ValidationFieldError } from 'payload'
import { KINDS } from '../lib/kinds'

const NAME = /^[a-z]+$/

const listOf = (names: string[]) => {
  const wrong = names.find((name) => !NAME.test(name))
  if (!names.length || wrong) throw new Error(`Wrong name ${wrong}`)
  return sql.raw(names.map((name) => `'${name}'`).join(', '))
}

const kinds = listOf(Object.keys(KINDS))

export const ofNoKind: Endpoint = {
  handler: async (req) => {
    const { rows } = await req.payload.db.drizzle.execute(
      sql`SELECT "id", "name" FROM "goods" WHERE "name" NOT IN (${kinds}) ORDER BY "id"`,
    )
    return Response.json({ rows, sizes: KINDS.shirt.sizes })
  },
  method: 'get',
  path: '/of-no-kind',
}

type Options = { least: number; seen: Record<string, string> }

const look = async (req: PayloadRequest, id: number | string, { least, seen }: Options) => {
  if (seen[id]) return { note: null }
  const good = await req.payload.findByID({ collection: 'goods', id, req })
  if (good.name === 'Ball') throw new Error('No balls')
  return { note: (good.stock ?? 0) < least ? `few of ${good.name}` : null }
}

const lookAtAll = async (req: PayloadRequest, options: { least: number }) => {
  const seen = (await req.payload.kv.get<Record<string, string>>('seen')) ?? {}
  const own = { ...options, seen }
  let changed = false
  let count = 0
  const failed: string[] = []
  const { docs } = await req.payload.find({ collection: 'goods', limit: 5, req, sort: 'id' })
  for (const { id, stock } of docs) {
    try {
      if (stock === null || stock === undefined) continue
      const { note } = await look(req, id, own)
      if (!note) continue
      seen[id] = note
      changed = true
    } catch (error) {
      failed.push((error as Error).message)
      if (failed.length > 1) break
    }
    count++
  }
  if (changed) await req.payload.kv.set('seen', seen)
  return { changed, count, failed, seen }
}

const cleanLater = (payload: BasePayload, args: { by: string }) => {
  void payload.kv.delete('unused').catch((error: unknown) => {
    payload.logger.warn({ by: args.by, error }, 'could not clean')
  })
}

export const lookAround: Endpoint = {
  handler: async (req) => {
    const by = req.user?.id
    cleanLater(req.payload, { by: `look:${by}` })
    return Response.json(await lookAtAll(req, { least: Number(req.query.least ?? 3) }))
  },
  method: 'post',
  path: '/look-around',
}

const checkLink = (link: unknown) => {
  const result: { errors: ValidationFieldError[]; link?: string } = { errors: [] }
  const { errors } = result
  if (typeof link === 'string') result.link = link.trim()
  else errors.push({ message: 'Not a text', path: 'link' })
  if (result.link === '//') errors.push({ message: 'Leads nowhere', path: 'link' })
  if (result.link?.includes(' ')) errors.push({ message: 'Has a space', path: 'link' })
  return result
}

export const validLink: CollectionBeforeValidateHook = ({ collection, data, req }) => {
  if (!data || data.link === undefined || data.link === null) return data
  const { errors, link } = checkLink(data.link)
  if (errors.length > 0) throw new ValidationError({ collection: collection.slug, errors, req })
  data.link = link
  return data
}
