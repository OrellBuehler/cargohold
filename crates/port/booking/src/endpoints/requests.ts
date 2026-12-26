import type { Endpoint } from 'payload'
import { APIError } from 'payload'
import { z } from 'zod'
import { env } from '../env'
import { codeSchema, itemSchema, requestSchema, searchSchema, staySchema } from '../lib/schemas'
import { TooMany, answerError, listErrors, readBody } from '../lib/validate'

export const requestEndpoints: Endpoint[] = [
  {
    path: '/request',
    method: 'post',
    handler: async (req) => {
      const parsed = requestSchema.safeParse(await req.json!())
      if (!parsed.success) {
        return Response.json({ errors: parsed.error.flatten().fieldErrors }, { status: 400 })
      }
      const { email, message, name, phone, topic } = parsed.data
      return Response.json(
        { email, known: env.TOPICS.includes(topic), length: message.length, name, phone: phone || null },
        { status: 201 },
      )
    },
  },
  {
    path: '/stay',
    method: 'post',
    handler: async (req) => {
      try {
        const { from, guests, to, ...rest } = staySchema.parse(await req.json!())
        if (guests > env.MAX_GUESTS) throw new TooMany(env.MAX_GUESTS)
        const nights = Math.ceil((to.getTime() - from.getTime()) / 86400000)
        if (nights > 30) throw new APIError('Too long', 413, { nights })
        return Response.json({ ...rest, from: from.toISOString(), nights, to, year: to.getFullYear() })
      } catch (error) {
        return answerError(error)
      }
    },
  },
  {
    path: '/code',
    method: 'post',
    handler: async (req) => {
      const { code } = await readBody(req, codeSchema)
      return Response.json({ code: code.toUpperCase() })
    },
  },
  {
    path: '/menu',
    method: 'post',
    handler: async (req) => {
      const result = await itemSchema.safeParseAsync(await req.json!())
      return result.success
        ? Response.json(result.data)
        : Response.json({ errors: listErrors(result.error), tree: z.treeifyError(result.error) }, { status: 400 })
    },
  },
  {
    path: '/find',
    method: 'get',
    handler: async (req) => {
      const query = searchSchema.safeParse(Object.fromEntries(req.searchParams))
      if (!query.success) {
        return new Response(z.prettifyError(query.error), { status: 400 })
      }
      const { limit, page, q, sort } = query.data
      const found = await req.payload.find({
        collection: 'rooms',
        limit,
        locale: req.locale,
        overrideAccess: true,
        page,
        sort,
        where: { name: { like: q } },
      })
      return Response.json({ limit: found.limit, names: found.docs.map((room) => room.name), page: found.page })
    },
  },
]
