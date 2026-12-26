import type { CollectionBeforeChangeHook } from 'payload'

export const mergeItems: CollectionBeforeChangeHook = ({ data }) => {
  if (!data.items?.length) return data
  for (let at = data.items.length - 1; at >= 0; at--) {
    if (!data.items[at].quantity) data.items.splice(at, 1)
  }
  const merged = {}
  for (const { title, price, quantity } of data.items) {
    merged[title] ??= { title, price, quantity: 0 }
    merged[title].quantity += quantity
  }
  data.items = Object.values(merged)
  data.items.sort((a, b) => b.price - a.price)
  return data
}
