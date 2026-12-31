import type { CollectionBeforeChangeHook } from 'payload'

const calls: string[] = []
const known = new Map<string, number>()

const call = (name: string) => {
  calls.push(name)
  return name
}

const numberOf = (name: string) => {
  const next = known.size
  if (!known.has(name)) known.set(name, next)
  return known.get(name)
}

const called = () => {
  const all = [...calls]
  calls.length = 0
  return all
}

export const before: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const old = data.name
    data.name = `${data.name}!`
    data.old = old
    return data
  },
  ({ data }) => {
    const { name, vat = name.length } = data
    data.name = 'new'
    return { name, now: data.name, vat }
  },
  ({ data }) => {
    const old = data.items
    const { price: first, ...rest } = data.items[0]
    data.items = data.items.map((item) => ({ ...item, price: item.price * 2 }))
    return { first, items: data.items, old, rest }
  },
  ({ data }) => {
    for (const item of data.items) {
      const { price } = item
      item.price = 0
      item.old = price
    }
    data.items.forEach((item) => {
      const names = item.names
      item.names = [...names].reverse()
      item.count = names.length
    })
    return data
  },
  ({ data }) => {
    const [first, second = 'none', ...others] = data.tags
    data.tags[0] = second
    data.tags[1] = first
    const { length } = data.tags
    data.tags.length = 1
    return { first, length, others, second, tags: data.tags }
  },
  ({ data }) => {
    const rename = (old: string, name: string) => {
      data.name = name
      return `${old} was ${data.name}`
    }
    const replace = (item) => {
      data.items[0] = { name: 'new' }
      return item.name
    }
    return { item: replace(data.items[0]), name: rename(data.name, 'new'), now: data.items[0] }
  },
  ({ data }) => {
    const isPaid = data.vat && call('paid')
    const name = data.name || call('name')
    const missing = data.missing ?? call('missing')
    const left = data.vat ? null : data.tags.shift()
    const last = data.vat && data.tags.pop()
    return { called: called(), isPaid: isPaid ?? null, last: last ?? null, left, missing, name, tags: data.tags }
  },
  ({ data }) => {
    const numbers = data.items.map((item) => numberOf(item.name))
    const { size } = known
    for (const [name, number] of known) {
      if (number > 0) known.delete(name)
    }
    const left = [...known.keys()]
    known.clear()
    return { left, numbers, size }
  },
  ({ data }) => {
    const all = [data.name]
    data.name = 'x'
    all.push(data.name)
    const total = data.items.reduce((sum, item) => sum + item.price, 0)
    data.items.push({ name: 'new', price: 10 })
    return { all, now: data.items.reduce((sum, item) => sum + item.price, 0), total }
  },
  ({ data }) => {
    const had = data.tags.includes('b')
    const joined = data.tags.join()
    data.tags = data.tags.filter((tag) => tag !== 'b')
    if (!had) data.tags.push('b')
    const text = `${data.name}-${data.vat}`
    data.name = text
    return { had, joined, name: data.name, tags: data.tags, text }
  },
]
