import type { CollectionBeforeChangeHook } from 'payload'

export const addTotal: CollectionBeforeChangeHook = ({ data, originalDoc }) => {
  const items = data?.items ?? originalDoc?.items ?? []
  const total = items.reduce((sum, item) => sum + (item.price || 0) * (item.quantity || 1), 0)
  return { ...data, total: Math.round(total * 100) / 100 }
}
