import type { Endpoint } from 'payload'

import { Forbidden } from 'payload'

export const downloadOrders: Endpoint = {
  handler: async (req) => {
    if (!req.user) {
      throw new Forbidden(req.t)
    }
    const { docs } = await req.payload.find({ collection: 'orders', limit: 1000, req, sort: 'number' })
    const rows = docs.map((order) => [order.number, order.state, order.total].join(';'))
    const csv = ['number;state;total', ...rows].join('\n')
    return new Response(csv, {
      headers: {
        'Content-Disposition': 'attachment; filename="orders.csv"',
        'Content-Type': 'text/csv',
      },
    })
  },
  method: 'get',
  path: '/orders.csv',
}
