import type { Endpoint } from 'payload'
import {
  answer,
  checkKey,
  checkOrigin,
  checkRooms,
  chosen,
  firstName,
  noStore,
  readTitle,
  redirectTo,
  refuse,
  requireAdmin,
  requireUser,
  roomOrResponse,
  sized,
  withUser,
} from '../lib/guards'

export const guardedEndpoints: Endpoint[] = [
  {
    path: '/guarded/plain',
    method: 'get',
    handler: async (req) => {
      if (!req.user) return refuse('Forbidden', 403)
      return answer({ ok: true })
    },
  },
  {
    path: '/guarded/key',
    method: 'get',
    handler: async (req) => {
      const refused = checkKey(req)
      if (refused) return refused
      return answer({ ok: true }, 201)
    },
  },
  {
    path: '/guarded/count',
    method: 'get',
    handler: async (req) => {
      const refused = await checkRooms(req, Number(req.query.max))
      if (refused !== null) {
        req.payload.logger.info('Too many rooms')
        return refused
      }
      return new Response(null, { status: 204 })
    },
  },
  {
    path: '/guarded/any',
    method: 'get',
    handler: async (req) => {
      const refused = checkKey(req) || (await checkRooms(req, 100)) || checkOrigin(req)
      return refused ?? answer(null)
    },
  },
  {
    path: '/guarded/user',
    method: 'get',
    handler: async (req) => {
      const guard = await requireUser(req)
      if ('response' in guard) return guard.response
      const { user } = guard
      return Response.json({ id: user.id, name: user.name })
    },
  },
  {
    path: '/guarded/admin',
    method: 'get',
    handler: async (req) => {
      const [refused, guard] = await Promise.all([checkOrigin(req), requireAdmin(req)])
      if (refused) return refused
      if (!guard.ok) return guard.response
      return Response.json({ name: guard.user.name })
    },
  },
  {
    path: '/guarded/title',
    method: 'post',
    handler: async (req) => {
      try {
        const { data, error } = await readTitle(req)
        if (error) return error
        if (data!.title === 'throw') throw new Error('Thrown')
        return Response.json(data)
      } catch (error) {
        return refuse(error instanceof Error ? error.message : 'Unknown', 500)
      }
    },
  },
  {
    path: '/guarded/rooms/:id',
    method: 'get',
    handler: async (req) => {
      const found = await roomOrResponse(req)
      if (found instanceof Response) return found
      return Response.json({ name: String(found.room.name).toUpperCase(), room: found.room })
    },
  },
  {
    path: '/guarded/name',
    method: 'get',
    handler: async (req) => {
      const [name, refused] = firstName(req)
      if (refused) return refused
      return Response.json({ name })
    },
  },
  {
    path: '/guarded/sizes',
    method: 'get',
    handler: async (req) => {
      let total = 0
      for (const value of String(req.query.values ?? '').split(',')) {
        const found = sized(value)
        if (found.kind === 'bad') return found.res
        total += found.size
      }
      return Response.json({ total })
    },
  },
  {
    path: '/guarded/headers',
    method: 'get',
    handler: async (req) => {
      const response = req.query.text ? new Response('text') : Response.json({ ok: true })
      if (response.ok && response.status === 200) response.headers.set('X-Checked', 'first')
      return noStore(response)
    },
  },
  {
    path: '/guarded/redirect',
    method: 'get',
    handler: async (req) => (req.query.to ? redirectTo(String(req.query.to)) : redirectTo('/', 301)),
  },
  { path: '/guarded/chosen', method: 'get', handler: async (req) => chosen(req) },
  {
    path: '/guarded/work',
    method: 'get',
    handler: async (req) =>
      withUser(req, async (user) => {
        if (user.name === 'Ada') return refuse('Not for Ada', 418)
        return Response.json({ id: user.id })
      }),
  },
]
