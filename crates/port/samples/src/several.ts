import type { CollectionBeforeChangeHook } from 'payload'

type Item = { name: string; price: number; count?: number }

const parted = (items: Item[]) => {
  const names: string[] = []
  const prices = new Map<string, number>()
  for (const { name, price } of items) {
    names.push(name)
    prices.set(name, (prices.get(name) ?? 0) + price)
  }
  return { names, prices, first: items[0]?.name ?? null }
}

const perhaps = (items: Item[], isOn: unknown) => {
  if (!isOn) return { found: null, count: 0 }
  const found = new Map(items.map((item) => [item.name, item.price]))
  return { found, count: found.size }
}

const later = async (tags: string[]) => {
  const names = await Promise.all(tags.map(async (tag) => tag.toUpperCase()))
  return { names, places: new Map(names.map((name, at) => [name, at])) }
}

const indexed = (items: Item[]) => ({ byName: new Map(items.map((item) => [item.name, item])) })

const outer = (items: Item[]) => parted(items.slice(1))

export const several: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const { names, prices, first } = parted(data.items)
    names.push('new')
    prices.delete('a')
    return { names, prices: Object.fromEntries(prices), first }
  },
  ({ data }) => {
    const found = parted(data.items)
    return { names: found.names, total: [...found.prices.values()].reduce((sum, own) => sum + own, 0) }
  },
  ({ data }) => {
    const { found, count } = perhaps(data.items, data.vat)
    const { found: none } = perhaps(data.items, false)
    return { found: found ? [...found] : null, count, has: found?.has('a') ?? 'no', none: none?.size ?? 0 }
  },
  async ({ data }) => {
    const { names, places } = await later(data.tags)
    return { names, places: names.map((name) => places.get(name)) }
  },
  ({ data }) => {
    const { byName } = indexed(data.items)
    return { names: [...byName.keys()], price: byName.get('a')?.price ?? null }
  },
  ({ data }) => {
    const { prices: own, first = 'none' } = outer(data.items)
    return { size: own.size, first }
  },
  ({ data }) => {
    const count = (tags: string[]) => {
      const counts = new Map<string, number>()
      for (const tag of tags) counts.set(tag, (counts.get(tag) ?? 0) + 1)
      return { counts, name: data.name }
    }
    const { counts, name } = count([...data.tags, 'x', 'x'])
    return { counts: Object.fromEntries(counts), name }
  },
]
