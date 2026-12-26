import type { Endpoint, PayloadHandler } from 'payload'
import { Forbidden, NotFound, ValidationError } from 'payload'
import { toCSV } from '../lib/csv'
import { slotsOf } from '../lib/time'

const free: PayloadHandler = async (req) => {
  const { payload, routeParams, searchParams } = req
  const room = await payload
    .findByID({ collection: 'rooms', id: routeParams?.id as string, req, overrideAccess: true })
    .catch(() => null)
  if (!room) throw new NotFound(req.t)

  const day = searchParams.get('day')
  if (!day || !/^\d{4}-\d{2}-\d{2}$/.test(day)) {
    throw new ValidationError(
      { errors: [{ message: 'Use the form YYYY-MM-DD', path: 'day' }] },
      req.t,
    )
  }
  const date = new Date(`${day}T00:00:00`)
  const taken = await payload.find({
    collection: 'bookings',
    where: {
      room: { equals: room.id },
      start: {
        greater_than_equal: date.toISOString(),
        less_than: new Date(date.getTime() + 86400000).toISOString(),
      },
    },
    pagination: false,
    sort: 'start',
    overrideAccess: true,
  })
  const starts = new Set(taken.docs.map((doc) => doc.start))
  const slots = slotsOf(date, room.open || '08:00', room.close || '18:00')
  return Response.json({ room: room.name, slots: slots.filter((slot) => !starts.has(slot)) })
}

const exportBookings: PayloadHandler = async (req) => {
  if (!req.user || !req.user.roles?.includes('admin')) throw new Forbidden(req.t)
  const rows: Record<string, unknown>[] = []
  let page = 1
  for (;;) {
    const result = await req.payload.find({
      collection: 'bookings',
      limit: 500,
      page,
      depth: 1,
      req,
      overrideAccess: true,
    })
    rows.push(
      ...result.docs.map(({ id, start, end, room, user }) => ({
        id,
        start,
        end,
        room: (room as any)?.name,
        user: (user as any)?.email,
      })),
    )
    if (!result.hasNextPage) break
    page += 1
  }
  const csv = toCSV(rows, [
    { key: 'id', title: 'ID' },
    {
      key: 'start',
      title: 'Start',
      format: (value) => String(value).slice(0, 16).replace('T', ' '),
    },
    { key: 'end', title: 'End' },
    { key: 'room', title: 'Room' },
    { key: 'user', title: 'User' },
  ])
  const name = `bookings-${new Date().toISOString().slice(0, 10)}.csv`
  return new Response(csv, {
    headers: {
      'Content-Type': 'text/csv; charset=utf-8',
      'Content-Disposition': `attachment; filename="${name}"`,
    },
  })
}

export const roomEndpoints: Endpoint[] = [
  { path: '/:id/free', method: 'get', handler: free },
  { path: '/export', method: 'get', handler: exportBookings },
]
