import type { CollectionBeforeChangeHook } from 'payload'

const add = (groups: Map<string, Set<string>>, key: string, value: string) => {
  const own = groups.get(key) ?? new Set()
  own.add(value)
  groups.set(key, own)
}

export const groups: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const names = new Map<string, Set<string>>()
    for (const item of data.items) {
      const own = names.get(item.price > 1 ? 'high' : 'low') ?? new Set<string>()
      own.add(item.name)
      own.add(item.name)
      names.set(item.price > 1 ? 'high' : 'low', own)
    }
    return { groups: [...names].map(([key, own]) => ({ key, names: [...own], size: own.size })) }
  },
  ({ data }) => {
    const names = new Map<string, Set<string>>()
    for (const tag of data.tags) add(names, tag.slice(0, 1), tag)
    add(names, 'z', 'last')
    const all = [...names.entries()].map(([key, own]) => `${key}:${[...own].join('+')}`)
    return { all, isKnown: names.get('z')?.has('last'), other: names.get('y')?.has('last') }
  },
  ({ data }) => {
    const prices = new Map<number, Set<string>>()
    for (const { name, price } of data.items) {
      if (!prices.has(price)) prices.set(price, new Set())
      prices.get(price)!.add(name)
    }
    return Array.from(prices, ([price, names]) => ({ price, names: Array.from(names) })).reduce(
      (all, own) => ({ ...all, [`price-${own.price}`]: own.names }),
      {},
    )
  },
  ({ data }) => {
    const names = new Map<string, Set<string>>([['a', new Set(['x', 'y', data.name])]])
    names.get('a')?.delete('x')
    const left = names.get('a')?.size
    names.get('a')!.clear()
    return { left, none: names.get('a')!.size }
  },
  ({ data }) => {
    const byKind: Record<string, Set<string>> = {}
    for (const item of data.items) (byKind[item.name ? 'named' : 'other'] ??= new Set()).add(`${item.name}`)
    return { named: [...(byKind.named ?? [])], others: byKind.other ? byKind.other.size : null }
  },
  ({ data }) => {
    const state = { seen: new Set<string>(), count: 0 }
    for (const tag of [...data.tags, ...data.tags]) {
      if (state.seen.has(tag)) continue
      state.seen.add(tag)
      state.count++
    }
    return { seen: [...state.seen], count: state.count }
  },
]
