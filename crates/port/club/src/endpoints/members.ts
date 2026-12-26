import type { Endpoint } from 'payload'
import { addDataAndFileToRequest, APIError, commitTransaction, initTransaction, killTransaction } from 'payload'
import { rankOf, ranks } from '../access'
import { chunk } from '../lib/list'

const columns = ['firstName', 'lastName', 'email', 'birthday'] as const

const parseLine = (line: string) => {
  const cells: string[] = []
  let cell = ''
  let quoted = false
  for (const letter of line) {
    if (letter === '"') quoted = !quoted
    else if (letter === ';' && !quoted) {
      cells.push(cell.trim())
      cell = ''
    } else cell += letter
  }
  cells.push(cell.trim())
  return cells
}

export const importMembers: Endpoint = {
  handler: async (req) => {
    if (rankOf(req.user) < ranks.indexOf('board')) throw new APIError('Not allowed', 403)
    await addDataAndFileToRequest(req)
    if (!req.file) throw new APIError('Send a CSV file.', 400)

    const [head, ...lines] = req.file.data
      .toString('utf-8')
      .replace(/^\uFEFF/, '')
      .split(/\r?\n/)
      .filter((line) => line.trim())
    const names = parseLine(head)
    const missing = columns.filter((column) => !names.includes(column))
    if (missing.length) throw new APIError(`Missing columns: ${missing.join(', ')}`, 400)

    const rows = lines.map((line) => {
      const cells = parseLine(line)
      return Object.fromEntries(names.map((name, index) => [name, cells[index] || null]))
    })
    const result = { created: 0, errors: [] as { line: number; message: string }[], updated: 0 }
    const isOwner = await initTransaction(req)
    try {
      for (const [part, group] of chunk(rows, 50).entries()) {
        const { docs: known } = await req.payload.find({
          collection: 'users',
          limit: 50,
          req,
          where: { email: { in: group.map((row) => row.email) } },
          overrideAccess: true,
        })
        const ids = new Map(known.map((user) => [user.email, user.id]))
        for (const [index, row] of group.entries()) {
          const line = part * 50 + index + 2
          if (!row.email) {
            result.errors.push({ line, message: 'No email address' })
            continue
          }
          const id = ids.get(row.email)
          if (id) {
            await req.payload.update({ id, collection: 'users', data: row, req, overrideAccess: true })
            result.updated++
          } else {
            await req.payload.create({
              collection: 'users',
              data: { ...row, password: crypto.randomUUID(), rank: 'member' },
              disableVerificationEmail: true,
              req,
              overrideAccess: true,
            })
            result.created += 1
          }
        }
      }
      if (isOwner) await commitTransaction(req)
    } catch (error) {
      await killTransaction(req)
      req.payload.logger.error({ err: error }, 'Import failed')
      throw error
    }
    return Response.json(result, { status: result.errors.length ? 207 : 200 })
  },
  method: 'post',
  path: '/import',
}

export const search: Endpoint = {
  handler: async (req) => {
    const text = req.query.q?.toString().trim() ?? ''
    if (text.length < 2) return Response.json({ results: [] })
    const limit = Math.min(Math.max(Number(req.query.limit) || 10, 1), 50)
    const collections = [
      { fields: ['title', 'place'], slug: 'events' },
      { fields: ['title', 'slug'], slug: 'news' },
      { fields: ['name'], slug: 'teams' },
    ] as const
    const found = await Promise.all(
      collections.map(async ({ fields, slug }) => {
        const { docs } = await req.payload.find({
          collection: slug,
          depth: 0,
          limit,
          overrideAccess: false,
          req,
          where: { or: fields.map((field) => ({ [field]: { like: text } })) },
        })
        return docs.map((doc) => ({
          id: doc.id,
          score: 'title' in doc && doc.title.toLowerCase().startsWith(text.toLowerCase()) ? 2 : 1,
          title: 'title' in doc ? doc.title : doc.name,
          type: slug,
        }))
      }),
    )
    const results = found
      .flat()
      .sort((a, b) => b.score - a.score || a.title.localeCompare(b.title))
      .slice(0, limit)
    return Response.json({ results })
  },
  method: 'get',
  path: '/search',
}

export const signUp: Endpoint = {
  handler: async (req) => {
    if (!req.user) throw new APIError('Log in first.', 401)
    const event = await req.payload.findByID({
      id: req.routeParams!.id as string,
      collection: 'events',
      depth: 0,
      disableErrors: true,
      req,
      overrideAccess: true,
    })
    if (!event) throw new APIError('This event does not exist.', 404)
    const guests = (event.guests ?? []) as (number | string)[]
    const waiting = (event.waiting ?? []) as (number | string)[]
    if ([...guests, ...waiting].includes(req.user.id)) {
      return Response.json({ message: 'You are on the list already.' })
    }
    const isFull = event.places != null && guests.length >= event.places
    const list = isFull ? 'waiting' : 'guests'
    const updated = await req.payload.update({
      id: event.id,
      collection: 'events',
      data: { [list]: [...(isFull ? waiting : guests), req.user.id] },
      req,
      overrideAccess: true,
    })
    return Response.json(
      { free: event.places ? event.places - (updated.guests?.length ?? 0) : null, list },
      { status: 201 },
    )
  },
  method: 'post',
  path: '/:id/sign-up',
}
