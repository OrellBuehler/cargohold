import type { CollectionBeforeChangeHook } from 'payload'

type Group = { count: number; names: string[]; share?: number; key?: string; last?: { at: number } }

export const stored: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const meta: Record<string, unknown> = {}
    data.meta = meta
    meta.title = data.name
    const rows: { row: Record<string, unknown>; at: number }[] = []
    for (const item of data.items) {
      const row: Record<string, unknown> = { name: item.name }
      rows.push({ row, at: rows.length })
      row.sum = item.price * (item.quantity ?? 1)
      if (row.name === 'b') row.isB = true
    }
    data.rows = rows
    return data
  },
  ({ data }) => {
    const groups: Record<string, Group> = {}
    for (const item of data.items) {
      ;(groups[item.name] ??= { count: 0, names: [] }).count += item.quantity ?? 1
      groups[item.name].names.push(...(item.names ?? []))
    }
    for (const group of Object.values(groups)) {
      group.share = group.count / data.items.length
      ;(group.last ??= { at: 0 }).at++
    }
    for (const [key, group] of Object.entries(groups)) {
      if (!group.names.length) continue
      group.key = `${key}:${group.names.length}`
    }
    Object.values(groups).forEach((group, index) => {
      group.names.push(String(index))
      group.names.sort()
    })
    data.groups = groups
    return data
  },
  ({ data }) => {
    const names: Record<string, string[]> = { 10: [], 9: [] }
    for (const tag of data.tags) (names[tag.trim().toLowerCase()] ||= []).push(tag)
    for (const list of Object.values(names)) list.reverse()
    for (const [name, list] of Object.entries(names)) list.push(name)
    Object.entries(names).forEach(([name, list], at) => {
      list.unshift(`${at}${name}`)
      if (list.length > 3) list.pop()
    })
    data.names = Object.entries(names)
    return data
  },
  ({ data }) => {
    const seen = new Map<string, Group>()
    for (const item of data.items) {
      const known = seen.get(item.name)
      if (known) known.count += 1
      else seen.set(item.name, { count: 1, names: [] })
    }
    for (const group of seen.values()) group.count *= 2
    for (const [key, group] of seen) group.key = key
    seen.forEach((group, key) => {
      group.names.push(key)
    })
    for (const group of [...seen.values()]) if (group.count > 2) group.share = 1
    data.seen = [...seen.entries()]
    return data
  },
  ({ data }) => {
    for (const item of data.items.filter((item) => item.price > 1)) item.price = Math.round(item.price * 1.1 * 100) / 100
    data.items
      .filter((item) => item.names)
      .filter((item) => item.names.length)
      .forEach((item) => {
        item.first = item.names[0]
      })
    const rows: number[][] = data.items.map((item) => [item.price, 1])
    rows.forEach((row) => {
      row.push(9)
      row.sort()
    })
    for (const row of rows) row.reverse()
    data.sorted = rows
    return data
  },
  ({ data }) => {
    const report: { missing: string[]; most?: string; names: string[] } = { missing: [], names: [] }
    const { missing, names: known } = report
    for (const { name, price } of data.items) {
      if (price === undefined) missing.push(name)
      else known.push(name)
      if (price > 2) report.most = name
    }
    const last = missing
    last.push('end')
    data.report = report
    data.all = [...missing, ...known]
    return data
  },
  ({ data }) => {
    const own = { more: { names: [] as string[] }, count: 0 }
    const {
      more: { names },
    } = own
    const seen: Record<string, number> = {}
    const options = { least: 1, seen }
    let changed = false
    const isKnown = (name: string, { least, seen }: { least: number; seen: Record<string, number> }) =>
      (seen[name] ?? 0) >= least
    for (const { name } of data.items) {
      if (isKnown(name, options)) continue
      seen[name] = (seen[name] ?? 0) + 1
      changed = true
      names.push(name)
      own.count++
    }
    if (changed) data.seen = [own, seen]
    return data
  },
]
