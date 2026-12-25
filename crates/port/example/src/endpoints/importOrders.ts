import type { Endpoint } from 'payload'

import { commitTransaction, initTransaction, killTransaction } from 'payload'

export const importOrders: Endpoint = {
  handler: async (req) => {
    if (!req.user?.roles?.includes('admin')) {
      return Response.json({ error: 'Unauthorized' }, { status: 401 })
    }
    const { orders } = await req.json()
    const ownsTransaction = await initTransaction(req)
    try {
      const ids = []
      for (const order of orders) {
        const { id } = await req.payload.create({
          collection: 'orders',
          context: { skipsSync: true },
          data: order,
          req,
        })
        ids.push(id)
      }
      if (ownsTransaction) {
        await commitTransaction(req)
      }
      return Response.json({ ids }, { status: 201 })
    } catch (error) {
      if (ownsTransaction) {
        await killTransaction(req)
      }
      throw error
    }
  },
  method: 'post',
  path: '/import',
}
