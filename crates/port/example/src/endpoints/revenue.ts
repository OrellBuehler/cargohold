import type { Endpoint } from 'payload'

export const revenue: Endpoint = {
  handler: async (req) => {
    const { docs } = await req.payload.find({ collection: 'orders', limit: 0 })
    const byDay = new Map()
    const byState = new Map()
    for (const order of docs) {
      const day = new Date(order.createdAt)
      day.setUTCHours(0, 0, 0, 0)
      const key = day.toISOString()
      if (!byDay.has(key)) {
        byDay.set(key, [])
      }
      byDay.get(key).push(order.total)
      byState.set(order.state, (byState.get(order.state) || 0) + order.total)
    }
    const days = [...byDay.entries()].map(([day, totals]) => ({
      day,
      sum: totals.reduce((sum, total) => sum + total, 0),
    }))
    days.sort((a, b) => (a.day < b.day ? -1 : 1))
    byState.forEach((sum, state) => {
      req.payload.logger.info(`${state}: ${sum}`)
    })
    const [first, ...others] = days
    return Response.json({
      days: others,
      first,
      states: Object.fromEntries(byState),
      total: byState.size,
    })
  },
  method: 'get',
  path: '/revenue',
}
