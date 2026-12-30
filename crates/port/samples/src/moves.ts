import type { CollectionBeforeChangeHook } from 'payload'

const parents: Record<string, string> = { abc: 'bcd', bcd: 'cde', cde: 'abc', b: 'a' }

const stored = async (text: string) => ({ text, size: text.length })

const parentOf = (value: unknown): null | string => {
  if (typeof value !== 'string') return null
  return parents[value] ?? null
}

const link = (route: string, name: string) => {
  const own = `${route}/${name}`
  return { own, upper: own.toUpperCase() }
}

const embedded = (value: string) => {
  let url: URL
  try {
    url = new URL(value)
  } catch {
    return value
  }
  if (url.hostname === 'example.com') {
    url.pathname = '/embed'
    return url.toString()
  }
  url.searchParams.delete('t')
  url.hash = ''
  return url.href
}

const each = async (work: (at: number) => Promise<void>) => {
  for (const at of [1, 2]) await work(at)
}

export const moves: CollectionBeforeChangeHook[] = [
  async ({ data }) => {
    const name = `${data.name}-1`
    const row = await stored(name)
    return { ...data, name, row, more: [name, { name }] }
  },
  async ({ data }) => {
    const name = String(data.name ?? 'none')
    const rows: unknown[] = []
    for (let at = 0; at < 3; at++) {
      const row = await stored(name)
      rows.push({ at, name, row })
    }
    return { ...data, rows }
  },
  ({ data }) => {
    const first = parentOf(data.name)
    const seen: string[] = []
    let own: null | string = first
    while (own !== null) {
      if (seen.includes(own)) break
      seen.push(own)
      own = parentOf(own)
    }
    return { ...data, first, seen }
  },
  ({ data }) => ({
    ...data,
    links: ['https://example.com/a?t=1', 'https://example.org/watch?t=1&v=2#x', 'no address', `${data.name}`].map(
      embedded,
    ),
  }),
  async ({ data }) => {
    const rows: unknown[] = []
    const name = `${data.name}!`
    const at = new Date(1_700_000_000_000)
    for (const round of ['a', 'b']) {
      await each(async (count) => {
        rows.push({ count, name, round, time: at.toISOString() })
      })
    }
    return { ...data, ...link(name, 'x'), rows, most: 5_000_000_000 }
  },
]
