import type { PayloadRequest } from 'payload'

type Person = { id: number; name?: string; roles?: string[] }
type Guard = { ok: true; user: Person } | { ok: false; response: Response }

export function refuse(message: string, status: number): Response {
  return Response.json({ error: message }, { status })
}

export const answer = (data: unknown, status = 200): Response =>
  new Response(JSON.stringify(data), {
    status,
    headers: { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' },
  })

export function checkKey(req: { headers: Headers }): Response | null {
  if (req.headers.get('x-key') !== 'wrong') return null
  return Response.json({ error: 'Wrong key' }, { status: 429, headers: { 'Retry-After': String(3) } })
}

export function checkOrigin(req: PayloadRequest): Response | undefined {
  const origin = req.headers.get('x-origin')
  if (origin && origin !== 'https://example.com') {
    return Response.json({ error: 'Wrong origin', origin }, { status: 403 })
  }
}

export async function checkRooms(req: PayloadRequest, max: number): Promise<Response | null> {
  const { totalDocs } = await req.payload.count({ collection: 'rooms', overrideAccess: true, req })
  if (totalDocs <= max) return null
  return new Response(`More than ${max}`, { status: 429, headers: { 'X-Checked': String(max) } })
}

export async function requireUser(req: PayloadRequest): Promise<Guard> {
  if (!req.user) return { ok: false, response: refuse('Log in first', 401) }
  return { ok: true, user: req.user as unknown as Person }
}

export async function requireAdmin(req: PayloadRequest): Promise<Guard> {
  const guard = await requireUser(req)
  if (!guard.ok) return guard
  if (!guard.user.roles?.includes('admin')) {
    return { ok: false, response: refuse(`Not for ${guard.user.name}`, 403) }
  }
  return guard
}

export async function readTitle(req: PayloadRequest): Promise<{ data?: { title: string }; error?: Response }> {
  try {
    const data = (await req.json?.()) as { title?: string }
    if (!data || typeof data.title !== 'string') return { error: refuse('No title', 422) }
    return { data: { title: data.title.trim() } }
  } catch {
    return { error: refuse('No JSON', 400) }
  }
}

export async function roomOrResponse(req: PayloadRequest) {
  const id = Number(req.routeParams?.id)
  if (!Number.isInteger(id)) return new Response('Wrong ID', { status: 400 })
  const room = await req.payload.findByID({
    collection: 'rooms',
    id,
    disableErrors: true,
    overrideAccess: true,
    req,
  })
  if (!room) return new Response(null, { status: 404 })
  return { room: { id: room.id, name: room.name } }
}

export function firstName(req: PayloadRequest): [string | null, Response | null] {
  const name = req.headers.get('x-name')
  if (!name) return [null, refuse('No name', 400)]
  return [name.split(' ')[0], null]
}

export function sized(value: string): { kind: 'bad'; res: Response } | { kind: 'good'; size: number } {
  switch (value) {
    case '':
      return { kind: 'bad', res: new Response('Empty', { status: 400 }) }
    case 'x':
      return { kind: 'bad', res: new Response('x', { status: 409 }) }
    default:
      return { kind: 'good', size: value.length }
  }
}

export function noStore(response: Response): Response {
  response.headers.set('Cache-Control', 'no-store, private')
  response.headers.append('X-Checked', 'yes')
  return response
}

export function redirectTo(path: string, status: 301 | 302 | 307 = 302): Response {
  const headers = new Headers()
  headers.set('Location', `https://example.com${path}`)
  return new Response(null, { status, headers })
}

export function chosen(req: PayloadRequest): Response {
  let response = answer({ is: 'first' })
  if (req.query.second) response = answer({ is: 'second' }, 202)
  return response
}

export async function withUser(req: PayloadRequest, work: (user: Person) => Promise<Response>): Promise<Response> {
  const guard = await requireUser(req)
  if (!guard.ok) return guard.response
  return await work(guard.user)
}
