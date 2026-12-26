import type { CollectionBeforeValidateHook } from 'payload'

export const planProject: CollectionBeforeValidateHook = async ({ data, operation, req }) => {
  if (!data) {
    return data
  }
  if (operation === 'create') {
    const last = await req.payload.find({
      collection: 'projects',
      depth: 0,
      limit: 1,
      req,
      sort: '-number',
    })
    const year = new Date().getFullYear()
    data.number = (last.docs[0]?.number ?? 0) + 1
    data.reference = `${year}-${data.number.toString().padStart(4, '0')}`
  }
  const start = new Date(data.start)
  const due = new Date(start)
  due.setDate(due.getDate() + 14)
  due.setHours(17, 0, 0, 0)
  data.due = due.toISOString()
  let next = new Date(start.getFullYear(), start.getMonth(), 1)
  while (next < due) {
    next = new Date(next.getTime() + 7 * 24 * 60 * 60 * 1000)
  }
  data.review = next
  data.counts = { views: 0 }
  data.counts.views++
  return data
}
