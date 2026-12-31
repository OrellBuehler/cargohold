import { sql } from '@payloadcms/db-postgres'
import { getAccessResults } from 'payload'
import type { BasePayload, Endpoint, PayloadRequest } from 'payload'

type As = 'club' | { user: PayloadRequest['user'] }

const allOf = async (
  payload: BasePayload,
  options: Pick<Parameters<BasePayload['find']>[0], 'overrideAccess' | 'sort' | 'user' | 'where'>,
) => {
  const titles: string[] = []
  for (let page = 1; ; page++) {
    const found = await payload.find({ collection: 'news', depth: 0, limit: 2, page, ...options })
    titles.push(...found.docs.map((own) => String(own.title)))
    if (!found.hasNextPage) return titles
  }
}

const titlesFor = (payload: BasePayload, as: As, title?: string) => {
  const access = as === 'club' ? { overrideAccess: true } : { overrideAccess: false, user: as.user }
  const where = title ? { title: { not_equals: title } } : {}
  return allOf(payload, { sort: ['title', 'id'], where, ...access })
}

export const titles: Endpoint = {
  handler: async (req) =>
    Response.json({
      all: await titlesFor(req.payload, 'club'),
      own: await titlesFor(req.payload, { user: req.user }),
      some: await titlesFor(req.payload, 'club', String(req.query.without)),
    }),
  method: 'get',
  path: '/titles',
}

const filtersOf = (query: PayloadRequest['query']) => {
  const where = [sql`"name" IS NOT NULL`]
  const having = [sql`count(*) > 0`]
  if (query.name) where.push(sql`"name" <> ${query.name}`)
  if (query.least) having.push(sql`sum("stock") >= ${Number(query.least)}`)
  return { having: sql.join(having, sql` AND `), where: sql.join(where, sql` AND `) }
}

export const totals: Endpoint = {
  handler: async (req) => {
    const { having, where } = filtersOf(req.query)
    const { rows } = await req.payload.db.drizzle.execute(
      sql`SELECT length("name") AS size, sum("stock")::int AS stock FROM "goods" WHERE ${where} GROUP BY 1 HAVING ${having} ORDER BY 1`,
    )
    return Response.json(rows)
  },
  method: 'get',
  path: '/totals',
}

const settingsOf = (payload: BasePayload) => {
  const { config } = payload
  const localization = config.localization || null
  const codes = localization ? localization.localeCodes : []
  const blocks = (config.blocks ?? []).map((block) => block.slug)
  return { blocks, codes, first: localization?.defaultLocale, locales: localization?.locales }
}

export const settings: Endpoint = {
  handler: (req) => Response.json(settingsOf(req.payload)),
  method: 'get',
  path: '/settings',
}

export const rights: Endpoint = {
  handler: async (req) => {
    const { canAccessAdmin, collections, globals } = await getAccessResults({ req })
    const { permissions } = await req.payload.auth({ headers: req.headers })
    return Response.json({
      canAccessAdmin,
      globals,
      isSame: permissions.canAccessAdmin === canAccessAdmin,
      news: collections?.news,
      users: collections?.users?.fields,
    })
  },
  method: 'get',
  path: '/rights',
}
