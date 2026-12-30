import type { CollectionBeforeChangeHook } from 'payload'

type Line = { text: string; width: number }
type Group = { name: string; ids: unknown[]; total?: number }

const wrap = (words: string[], most: number) => {
  const lines: Line[] = []
  for (const word of words) {
    const last = lines[lines.length - 1]
    if (last && last.width + word.length < most) {
      last.text += ` ${word}`
      last.width += word.length + 1
    } else {
      lines.push({ text: word, width: word.length })
    }
  }
  return lines
}

const pages = (items, size: number) => {
  const all: { items: unknown[]; full: boolean }[] = [{ items: [], full: false }]
  for (const item of items) {
    if (all.at(-1).items.length >= size) {
      all.at(-1).full = true
      all.push({ items: [], full: false })
    }
    all.at(-1).items.push(item.name)
  }
  return all
}

export const growing: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const groups: Group[] = []
    let current: Group | null = null
    for (const item of data.items) {
      if (!current || current.name !== item.name) {
        current = { name: item.name, ids: [] }
        groups.push(current)
      }
      current.ids.push(item.id)
      current.total = (current.total ?? 0) + item.price
    }
    return { groups, last: current?.name }
  },
  ({ data }) => {
    const groups: Group[] = []
    let current: Group | undefined
    for (const [index, item] of data.items.entries()) {
      if (index % 2 === 0) {
        current = { name: `${item.name} ${index}`, ids: [index] }
        groups.push(current)
      } else {
        current.ids.push(item.id, ...item.names)
      }
    }
    if (current) current.total = groups.length
    return { groups }
  },
  ({ data }) => ({
    lines: wrap([...data.tags, ...data.tags, data.name], 8),
    pages: pages(data.items, 2),
  }),
  ({ data }) => {
    const queue = [data.content.root]
    const types: string[] = []
    for (const node of queue) {
      types.push(node.type)
      for (const child of node.children ?? []) queue.push(child)
    }
    return { types, size: queue.length }
  },
  ({ data }) => {
    const list = [...data.tags]
    const seen: string[] = []
    for (const [index, tag] of list.entries()) {
      if (list.length < 9) list.push(`${tag}${index}`)
      seen.push(`${index}:${tag}`)
    }
    return { list, seen }
  },
  ({ data }) => {
    for (const item of data.items) {
      item.price += 1
      if (item.price > 10 && data.items.length < 6) data.items.push({ id: 9, name: item.name, price: 1 })
    }
    return data
  },
  ({ data }) => {
    data.tags.length = Math.min(data.tags.length, 2)
    const rest = data.items.map((item) => item.name)
    const all: string[] = []
    while (rest.length > 0) {
      all.push(rest.splice(0, 2).join('+'))
      if (all.length === 1) all.push('first')
    }
    const own = [...all]
    all.length = 0
    all.push(`${own.length}`)
    data.names = { all, own }
    return data
  },
  ({ data }) => {
    const byName: Record<string, Group> = {}
    const groups: Group[] = []
    for (const item of data.items) {
      let group = byName[item.name]
      if (!group) {
        group = { name: item.name, ids: [] }
        byName[item.name] = group
      }
      group.ids.push(item.id)
    }
    for (const group of Object.values(byName)) groups.push(group)
    return { byName, groups }
  },
]
