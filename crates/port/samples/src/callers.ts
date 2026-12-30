import { APIError, type CollectionBeforeChangeHook } from 'payload'

type Row = { name: string; price: number; quantity?: number }

const twice = (work: (at: number) => void) => {
  work(1)
  work(2)
}

function picked<T>(items: T[], isRight: (item: T) => boolean): T[] {
  const found: T[] = []
  for (const item of items) if (isRight(item)) found.push(item)
  return found
}

async function inBatches<T>(items: T[], size: number, work: (item: T, at: number) => Promise<void>) {
  for (let start = 0; start < items.length; start += size) {
    await Promise.all(items.slice(start, start + size).map((item, at) => work(item, start + at)))
  }
}

async function later<T>(work: () => Promise<T>): Promise<T> {
  await Promise.resolve()
  return work()
}

async function priceOf(row: Row): Promise<number> {
  if (row.price < 0) throw new APIError(`${row.name} is too cheap`, 400)
  return row.price * (row.quantity ?? 1)
}

function namesIn(rows: Row[]): Set<string> {
  const names = new Set<string>()
  for (const row of rows) names.add(row.name)
  return names
}

function countInto(counts: Map<string, number>, name: string) {
  counts.set(name, (counts.get(name) ?? 0) + 1)
}

export const callers: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    let sum = 0
    const seen = new Set<string>()
    twice((at) => {
      sum += at
    })
    sum *= 10
    twice((at) => {
      if (at > 1) return
      sum += at * sum
    })
    data.sum = sum
    data.own = picked(data.tags, (tag) => {
      const name = tag.trim().toLowerCase()
      if (seen.has(name)) return false
      seen.add(name)
      return true
    })
    data.seen = seen.size
    return data
  },
  async ({ data }) => {
    let total = 0
    const names: string[] = []
    const byName: Record<string, number> = {}
    await inBatches(data.items as Row[], 2, async (row, at) => {
      const price = await priceOf(row)
      total += price
      names.push(`${at}${row.name}`)
      byName[row.name] = (byName[row.name] ?? 0) + price
    })
    data.total = Math.round(total * 100) / 100
    data.names = names
    data.byName = byName
    return data
  },
  async ({ data }) => {
    let last: Row | null = null
    let message = 'fine'
    try {
      await later(async () => {
        for (const row of data.items as Row[]) {
          if ((await priceOf(row)) > 5) last = row
        }
        if (!last) throw new Error('Nothing is dear')
      })
    } catch (error) {
      message = (error as Error).message
    }
    data.last = last
    data.message = message
    return data
  },
  async ({ data }) => {
    let sizes = [1, 2]
    if (data.tags.length > 2) sizes = [3]
    data.sizes = await later(async () => sizes.map((size) => size * data.items.length))
    const counts = new Map<string, number>()
    for (const row of data.items) countInto(counts, row.name)
    data.counts = Object.fromEntries(counts)
    data.known = [...namesIn(data.items)].join()
    return data
  },
  ({ data }) => {
    data.kept = data.tags.filter((tag) => {
      if (tag === 'C') throw new APIError('No C', 400)
      return tag.length > 1
    })
    return data
  },
  ({ data }) => {
    const found = data.items.find((row) => {
      if (row.price < 0) throw new APIError(`No price: ${row.name}`, 400)
      return row.price > 1
    })
    data.found = found?.name
    data.at = data.items.findIndex((row) => {
      if (row.price === 12) throw new Error('Twelve')
      return row.name === 'a'
    })
    return data
  },
  ({ data }) => {
    data.areFine = data.items.every((row) => {
      if (row.id === 0) throw new Error('No id')
      return row.price > 0
    })
    data.isSome = data.items.some((row) => {
      if (!row.name) throw new Error('No name')
      return row.quantity === 4
    })
    return data
  },
  ({ data }) => {
    data.sum = data.items.reduce((sum, row) => {
      if (row.price < 0) throw new APIError('Too cheap', 400)
      if (row.price === 0) return sum
      return sum + row.price
    }, 0)
    data.groups = data.items.reduce<Record<string, number[]>>((groups, row, at) => {
      ;(groups[row.name] ??= []).push(at)
      return groups
    }, {})
    return data
  },
  ({ data }) => {
    const queue = [1, 2]
    const seen: number[] = []
    for (const item of queue) {
      seen.push(item)
      if (item < 6) queue.push(item + 2)
    }
    data.seen = seen
    const list = [...data.tags]
    for (let at = list.length - 1; at >= 0; at--) if (list[at].length > 1) list.splice(at, 1)
    data.list = list
    return data
  },
  async ({ data }) => {
    data.kind = (() => {
      switch (data.items.length) {
        case 1:
          return 'one'
        case 3:
          return 'three'
        default:
          return `${data.items.length} items`
      }
    })()
    let dear = 'none'
    data.total = await (async (min: number) => {
      let total = 0
      for (const row of data.items as Row[]) {
        total += await priceOf(row)
        if (row.price > 5) dear = row.name
      }
      return Math.max(total, min)
    })(3)
    data.dear = dear
    return data
  },
]
