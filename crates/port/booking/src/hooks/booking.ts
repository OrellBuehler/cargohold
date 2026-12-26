import type {
  CollectionAfterChangeHook,
  CollectionAfterDeleteHook,
  CollectionAfterReadHook,
  CollectionBeforeChangeHook,
  CollectionBeforeDeleteHook,
} from 'payload'
import { ClosedError, QuotaError } from '../lib/errors'
import { DAY, WEEKDAY_NAMES, addMinutes, isWeekend, overlaps } from '../lib/time'
import { notify } from '../lib/notify'

const MAX_BOOKINGS = Number(process.env.MAX_BOOKINGS) || 5
const durations = new Map([
  ['short', 30],
  ['long', 90],
])

export const planBooking: CollectionBeforeChangeHook = async ({
  data,
  operation,
  req,
  originalDoc,
}) => {
  const { payload, user } = req
  const start = new Date(data.start ?? originalDoc?.start)
  if (isWeekend(start)) {
    throw new ClosedError(WEEKDAY_NAMES[start.getDay()])
  }
  if (Number.isNaN(start.getTime())) {
    throw new Error('Invalid start')
  }
  const end = addMinutes(start, durations.get(data.kind) ?? 60)

  if (operation === 'create' && user) {
    const { totalDocs } = await payload.count({
      collection: 'bookings',
      where: {
        user: { equals: user.id },
        start: { greater_than: new Date(Date.now() - 7 * DAY).toISOString() },
      },
      req,
      overrideAccess: true,
    })
    if (totalDocs >= MAX_BOOKINGS) throw new QuotaError(MAX_BOOKINGS, totalDocs)
  }

  const { docs: others } = await payload.find({
    collection: 'bookings',
    where: {
      and: [
        { room: { equals: typeof data.room === 'object' ? data.room.id : data.room } },
        ...(originalDoc?.id ? [{ id: { not_equals: originalDoc.id } }] : []),
        { start: { less_than: end.toISOString() } },
      ],
    },
    limit: 200,
    req,
    overrideAccess: true,
  })
  const own = { start: start.toISOString(), end: end.toISOString() }
  const conflict = others.find((other) => overlaps(own, other as any))
  if (conflict) {
    throw new QuotaError(1)
  }

  data.start = own.start
  data.end = own.end
  if (operation === 'create') {
    data.user = data.user ?? user?.id
    data.code = Math.random().toString(36).slice(2, 8).toUpperCase()
  }
  return data
}

export const tellBooking: CollectionAfterChangeHook = async ({
  doc,
  previousDoc,
  operation,
  req,
}) => {
  const changes = ['start', 'end', 'room'].filter(
    (key) => JSON.stringify(doc[key]) !== JSON.stringify(previousDoc?.[key]),
  )
  if (operation === 'create' || changes.length) {
    void notify(req, { event: `booking.${operation}d`, data: { id: doc.id, changes } })
  }
}

export const protectPast: CollectionBeforeDeleteHook = async ({ id, req }) => {
  const booking = await req.payload.findByID({
    collection: 'bookings',
    id,
    depth: 0,
    disableErrors: true,
    overrideAccess: true,
  })
  if (booking && new Date(booking.end) < new Date()) {
    throw new Error('Past bookings cannot be deleted')
  }
}

export const cleanUp: CollectionAfterDeleteHook = async ({ id, req: { payload }, req }) => {
  await payload.delete({ collection: 'comments', where: { booking: { equals: id } }, req, overrideAccess: true })
}

export const addDuration: CollectionAfterReadHook = ({ doc }) => {
  const minutes = (new Date(doc.end).valueOf() - new Date(doc.start).valueOf()) / 60000
  const hours = Math.floor(minutes / 60)
  return {
    ...doc,
    duration: `${hours}h ${minutes % 60}m`,
    day: WEEKDAY_NAMES[new Date(doc.start).getDay()],
  }
}
