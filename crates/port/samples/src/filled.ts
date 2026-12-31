import type { CollectionBeforeChangeHook } from 'payload'

type Doc = Record<string, unknown>
type Found = { path: string; type: string }
type Change = { from: string; to: string; count: number }

const collect = (node: unknown, path: string, found: Found[]) => {
  if (Array.isArray(node)) {
    for (const child of node) collect(child, path, found)
    return
  }
  if (!node || typeof node !== 'object') return
  const own = node as Doc
  if (own.type) found.push({ path, type: String(own.type) })
  for (const [key, child] of Object.entries(own)) collect(child, `${path}.${key}`, found)
}

const change = (value: unknown, own: Change) => {
  if (String(value) !== own.from) return value
  own.count++
  return own.to
}

const changeAll = (node: unknown, own: Change): unknown => {
  if (Array.isArray(node)) return node.map((child) => changeAll(child, own))
  if (!node || typeof node !== 'object') return node
  let record = node as Doc
  for (const [key, child] of Object.entries(record)) {
    const next = key === 'text' ? change(child, own) : changeAll(child, own)
    record = next === record[key] ? record : { ...record, [key]: next }
  }
  return record
}

const measure = (node: Doc, sizes: { deepest: number; all: number }, depth = 0) => {
  sizes.all++
  if (depth > sizes.deepest) sizes.deepest = depth
  for (const child of (node.children as Doc[]) ?? []) measure(child, sizes, depth + 1)
}

const numberOf = (value: unknown): null | number => {
  if (typeof value === 'number') return value
  if (value && typeof value === 'object' && 'price' in value) return Number((value as Doc).price)
  return null
}

const nameOf = async (item: Doc): Promise<null | string> => {
  await Promise.resolve()
  return item.name ? String(item.name) : null
}

export const filled: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const found: Found[] = []
    collect(data.content, 'content', found)
    collect(data.items, 'items', found)
    return { found, count: found.length }
  },
  ({ data }) => {
    const own = { from: 'world', to: 'moon', count: 0 }
    const next = changeAll(data.content, own)
    return { next, count: own.count }
  },
  ({ data }) => {
    const sizes = { deepest: 0, all: 0 }
    measure(data.content.root, sizes)
    measure(data.content.root, sizes, 1)
    return sizes
  },
  ({ data }) => ({
    numbers: [...data.items, 3, 'x', null].map(numberOf).filter((own): own is number => own !== null),
  }),
  async ({ data }) => {
    const names = await Promise.all(data.items.map(nameOf))
    return {
      names: names.filter((name) => name !== null),
      missing: names.filter((name) => name === null).length,
    }
  },
  ({ data }) => {
    const groups = data.items.map((item) => {
      const found: Found[] = []
      collect(data.content, item.name, found)
      return found.length
    })
    return { groups }
  },
]
