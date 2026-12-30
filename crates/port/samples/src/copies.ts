import type { CollectionBeforeChangeHook } from 'payload'

type Item = { id: number | string; name: string; names?: string[]; price: number; quantity?: number } & Record<string, any>

const withTag = (tags: string[] | undefined, tag: string) => {
  const own = [...(tags ?? [])]
  own.push(tag)
  return own
}

const renamed = (item: Item, name: string): Item => {
  const own = { ...item }
  own.name = name
  return own
}

const deep = <T>(value: T): T => JSON.parse(JSON.stringify(value))

const cheapestFirst = (items: Item[]) => {
  const own = items.slice()
  own.sort((a, b) => a.price - b.price)
  return own
}

const numbered = (items: Item[]) => {
  let position = 0
  return items.map((item) => {
    const own = { ...item, position }
    position += 1
    own.label = `${own.position}: ${own.name}`
    return own
  })
}

export const copies: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const { items, tags } = JSON.parse(JSON.stringify(data))
    items.sort((a: Item, b: Item) => a.price - b.price)
    items[0].isFirst = true
    tags.push('new')
    for (const item of items) item.seen = true
    return { items, tags, before: data.items, old: data.tags }
  },
  ({ data }) => {
    let { tags, more } = JSON.parse(JSON.stringify(data))
    if (!more) more = []
    more.push(tags.length)
    tags = tags.filter((tag: string) => tag !== 'a')
    tags.push('z')
    return { more, tags, old: data.tags }
  },
  ({ data }) => {
    const own = { ...data }
    own.tags = [...(data.tags ?? []), 'x']
    own.tags.push('y')
    own.meta = { ...(data.meta ?? {}), size: own.tags.length }
    own.meta.size += 1
    return { own, old: data.tags }
  },
  ({ data }) => {
    const byName = new Map<string, { count: number; total: number }>()
    for (const item of data.items as Item[]) {
      const own = byName.get(item.name) ?? { count: 0, total: 0 }
      own.count += 1
      own.total += item.price
      byName.set(item.name, own)
    }
    return { groups: Object.fromEntries(byName), items: data.items }
  },
  ({ data }) => {
    const own = structuredClone(data.items) as Item[]
    for (const item of own) item.name = `${item.name}!`
    own[0].names = withTag(own[0].names, 'first')
    own.push({ id: 9, name: 'last', price: 0 })
    return { own, items: data.items }
  },
  ({ data }) => {
    const own = (data.items as Item[]).map((item) => ({ ...item }))
    own.forEach((item, at) => {
      item.at = at
    })
    own[0].price = 100
    return { own, items: data.items }
  },
  ({ data }) => {
    let { meta } = data
    meta = { ...meta }
    meta.title = data.name
    return { ...data, content: null, meta }
  },
  ({ data }) => {
    data.tags = withTag(data.tags, 'one')
    data.tags = withTag(data.tags, 'two')
    data.items = (data.items as Item[]).map((item) => renamed(item, item.name.toUpperCase()))
    data.items[0].isFirst = true
    return data
  },
  ({ data }) => {
    const sorted = cheapestFirst(data.items)
    return { cheapest: sorted[0].name, sorted: sorted.map((item) => item.price), items: data.items }
  },
  ({ data }) => {
    const all = numbered(data.items)
    all[0].label += '?'
    return { all, items: data.items }
  },
  ({ data }) => {
    const own = deep(data.content)
    own.root.children.push({ type: 'end' })
    own.root.type = 'top'
    return { own, content: data.content }
  },
  ({ data }) => {
    const { content, items, ...rest } = data
    rest.name = 'other'
    delete rest.password
    return { rest, name: data.name, count: items.length, type: content.root.type }
  },
  ({ data }) => {
    const first = { ...data.items[0] }
    first.name = 'copy'
    const last = Object.assign({}, data.items[data.items.length - 1], { isLast: true })
    last.name = 'last'
    return { first, last, items: data.items }
  },
  ({ data }) => {
    const totals = (data.items as Item[]).reduce<Record<string, { ids: unknown[]; sum: number }>>((all, item) => {
      const own = all[item.name] ?? { ids: [], sum: 0 }
      own.sum += item.price
      own.ids.push(item.id)
      all[item.name] = own
      return all
    }, {})
    for (const total of Object.values(totals)) total.sum = Math.round(total.sum * 10) / 10
    return { totals, items: data.items }
  },
  ({ data }) => {
    let list = data.lines
    if (!Array.isArray(list)) list = []
    list = [...list, { a: 3 }]
    list.push({ a: 4 })
    return { list, lines: data.lines ?? null }
  },
  ({ data }) => {
    const items = data.items as Item[]
    for (const item of items) {
      const names = item.names ? [...item.names] : []
      names.push(item.name)
      item.names = names
      item.names.sort()
    }
    data.first = items[0].names?.[0]
    return data
  },
  ({ data }) => {
    const item = data.items.find((own: Item) => own.price > 1)
    if (item) {
      item.name = 'found'
      item.names = withTag(item.names, 'found')
    }
    return data
  },
  ({ data }) => {
    const chunks: Item[][] = []
    for (const item of data.items as Item[]) {
      const last = chunks[chunks.length - 1]
      if (last && last.length < 2) last.push(item)
      else chunks.push([item])
    }
    return { chunks }
  },
  ({ data }) => {
    const result: Record<string, any> = {}
    for (const [key, value] of Object.entries(data)) {
      if (Array.isArray(value)) result[key] = [...value].reverse()
    }
    result.tags.push('end')
    return { result, tags: data.tags }
  },
  ({ data }) => {
    const base = { flags: { a: true }, list: [1] as number[] }
    const one = { ...base, flags: { ...base.flags, b: true } }
    one.flags.a = false
    one.list = one.list.concat(2)
    one.list.push(3)
    return { base, one, name: data.name }
  },
  ({ data }) => {
    let lines = data.lines ?? []
    lines = lines.filter((line: any) => line.a > 1)
    lines.push({ a: 4 })
    data.lines = lines
    return data
  },
  ({ data }) => {
    let lines = data.lines
    if (!Array.isArray(lines)) lines = []
    lines.push({ a: 4 })
    data.lines = lines
    return data
  },
  ({ data }) => {
    let { tags } = data
    if (tags.length > 3) tags = tags.join(' ').split(' ')
    tags.sort()
    return { ...data, content: null, tags }
  },
  ({ data }) => {
    let { meta } = data
    if (!meta) meta = {}
    meta.size = data.items.length
    return { ...data, content: null, meta }
  },
  ({ data }) => {
    let current = data.items[0]
    current.seen = true
    data.items[0] = current
    if (data.items.length > 2) current = { name: 'many' }
    return { items: data.items, current }
  },
  ({ data, originalDoc }) => {
    let history = originalDoc?.tags ?? []
    history.push(data.name)
    history = history.slice(-3)
    data.history = history
    return data
  },
  ({ data }) => {
    const first = data.items[0]
    const list = data.items.map((item: Item, at: number) => ({
      name: item.name,
      isMain: item === first,
      isFirst: data.items.indexOf(item) === 0,
      isOwn: item === data.items[at],
    }))
    return { list }
  },
  ({ data }) => {
    const tag = data.tags.at(-1)
    const [first] = data.items
    return {
      tags: data.tags.filter((own: string, at: number) => own !== tag && data.tags.indexOf(own) === at),
      items: data.items.filter((item: Item) => item !== first && item.name),
    }
  },
  ({ data }) => {
    let best: Item | null = null
    for (const item of data.items as Item[]) {
      item.sum = item.price * (item.quantity ?? 1)
      if (!best || item.sum > best.sum) best = item
    }
    return { best: best?.name, sum: best?.sum, items: data.items }
  },
  ({ data }) => {
    const names = data.items.map((item: Item) => item.name)
    const count = data.items.length
    const cheap = data.items.filter((item: Item) => item.price < 3)
    const { name } = data.items[0]
    data.items.forEach((item: Item, at: number) => {
      item.name = `${at}`
    })
    data.items.push({ id: 7, name: 'new' })
    return { names, count, name, cheap: cheap.length, items: data.items }
  },
]
