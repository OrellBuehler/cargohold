import type { FieldHook } from 'payload'

export const countOrders: FieldHook = async ({ operation, req, value }) => {
  if (operation === 'create' && !value) {
    const { totalDocs } = await req.payload.count({ collection: 'orders', req })
    return `A-${String(totalDocs + 1).padStart(6, '0')}`
  }
  return value
}
