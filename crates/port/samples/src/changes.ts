import type { CollectionBeforeChangeHook } from 'payload'

const label = (item) => `${item.name} (${item.price})`

export const changes: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const { internal, ...rest } = data
    delete rest.password
    return rest
  },
  ({ data }) => {
    data.tags = data.tags
      ?.map((tag) => tag.trim().toLowerCase())
      .filter((tag, index, all) => all.indexOf(tag) === index)
    return data
  },
  ({ data }) => {
    data.lines = data.items?.map((line, index) => ({ ...line, position: index + 1 }))
    let price = 0
    for (const [index, item] of data.items.entries()) {
      price += item.price * (index + 1)
    }
    data.price = price
    return data
  },
  ({ data }) => {
    data.items?.forEach((item, index) => {
      item.total = item.price * item.quantity * (1 + data.vat)
      item.position = index
    })
    for (const line of data.lines || []) {
      line.checked = true
    }
    return data
  },
  ({ data }) => {
    const seen = new Set()
    data.items = data.items.filter((item) => {
      if (seen.has(item.id)) return false
      seen.add(item.id)
      return true
    })
    data.seen = [...seen]
    data.has = seen.has(1)
    data.size = seen.size
    return data
  },
  ({ data }) => {
    data.labels = data.items.map(label)
    data.names = data.items
      .flatMap((item) => item.names || [])
      .sort((a, b) => {
        if (a.length < b.length) return -1
        if (a.length > b.length) return 1
        return 0
      })
    data.first = data.items.at(-1)?.name
    data.at = data.items.findIndex((item) => item.isMain)
    return data
  },
  ({ data }) => {
    const totals = new Map()
    const [first, ...others] = data.items
    for (const { name, quantity } of others) totals.set(name, (totals.get(name) || 0) + quantity)
    data.first = first
    data.size = totals.size
    data.totals = Object.fromEntries(totals)
    data.keys = Array.from(totals.keys())
    data.sums = [...totals.values()]
    data.pairs = [...totals]
    return data
  },
  ({ data }) => {
    const byName = {}
    data.items.forEach((item) => {
      byName[item.name] = byName[item.name] || []
      byName[item.name].push(item.id)
    })
    data.byName = byName
    data.some = data.items.some((item, index) => item.id === index)
    data.every = data.items.every((item) => item.price > 0)
    data.last = data.items.findLast((item) => item.price > 1)
    data.big = data.items
      .filter((item) => item.price > 1)
      .map((item) => item.price)
      .sort((a, b) => b - a)
    data.reversed = [...data.tags].reverse()
    data.text = Buffer.from(data.name).toString('base64')
    data.back = Buffer.from(data.text, 'base64').toString()
    return data
  },
  ({ data }) => {
    const copy = structuredClone(data)
    copy.items.unshift({ name: 'new' })
    copy.items.push({ name: 'end' })
    copy.items.reverse()
    copy.tags.sort()
    Object.assign(copy, { a: 1, b: data.name })
    copy.short = Object.entries(data.items[0]).map(([key, value]) => `${key}=${value}`)
    copy.nested = data.items.map(({ names }) => names).flat()
    return copy
  },
  ({ data }) => {
    const keys = Object.keys(data)
    const values = data.items.map((item) => Object.values(item))
    const entries = Object.entries(data.items[0])
    const other = Object.keys(data.items[0])
    let add = data.vat + 1
    add = add + data.vat
    return { keys, values, entries, other, add, sum: (1 + data.vat) * 2 }
  },
  ({ data }) => {
    const copy = { ...data, name: 'other' }
    const parts = []
    for (const tag of data.tags) {
      const part = { ...copy, tag }
      parts.push(part.tag + part.name)
    }
    const { items } = structuredClone(data)
    const names = items[0].names || []
    names.push('new')
    new Error('never thrown')
    if (data.vat > 1) return { ...data, parts }
    return { ...data, parts, names, name: copy.name, both: [{ ...copy }, { ...copy, vat: 1 }] }
  },
  ({ data }) => {
    const conditions = [{ isPublic: { equals: true } }]
    if (data.name) conditions.push({ author: { equals: data.name } })
    conditions.push(...data.tags.map((tag) => ({ tags: { contains: tag } })))
    const own = { tenant: { in: data.items.map(({ id }) => id) } }
    return { all: { ...own, or: conditions }, some: { and: [own, ...conditions] } }
  },
]
