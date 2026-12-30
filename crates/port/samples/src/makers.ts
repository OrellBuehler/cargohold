import type { CollectionBeforeChangeHook } from 'payload'
import { createHash } from 'node:crypto'

const store = (items) => ({
  count: () => items.length,
  named: (name: string) => items.filter((item) => item.name === name),
  first: (name: string) => items.find((item) => item.name === name) ?? null,
})

const priced = (items) => {
  const total = (list) => list.reduce((sum, item) => sum + item.price, 0)
  const isCheap = (item) => item.price < 3
  return { sum: () => total(items), cheapSum: () => total(items.filter(isCheap)) }
}

type Attempts<T> = { run: (attempt: number) => Promise<T>; times?: number; onFail?: (text: string) => void }

const attempts = async <T>({ run, times = 2, onFail }: Attempts<T>) => {
  let last: unknown
  for (let attempt = 1; attempt <= times; attempt++) {
    try {
      return await run(attempt)
    } catch (error) {
      last = error
      onFail?.(`${attempt}: ${(error as Error).message}`)
    }
  }
  throw last
}

const eachOf = async (items, { onItem, skip }: { onItem: (item) => Promise<void>; skip?: string }) => {
  let done = 0
  for (const item of items) {
    if (item.name === skip) continue
    await onItem(item)
    done += 1
  }
  return done
}

const checked = async (item) => {
  if (!item.quantity) throw new Error(`None of ${item.name}`)
  return item.quantity
}

const keyOf = (text: string) =>
  BigInt.asIntN(64, BigInt(`0x${createHash('sha256').update(text).digest('hex').slice(0, 16)}`)).toString()

const sortedKeys = (names: string[]) =>
  [...new Set(names)]
    .map((name) => keyOf(name))
    .sort((a, b) => (BigInt(a) < BigInt(b) ? -1 : BigInt(a) > BigInt(b) ? 1 : 0))

const problem = async (name: string) => new Error(`Problem with ${name}`)

const LETTERS = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789'
const NOTE =
  'A long text that is used in more than one place, so that it is worth a name of its own in the code that is written'

const mix = (text: string) => {
  let hash = 0x811c9dc5
  for (let i = 0; i < text.length; i++) {
    hash ^= text.charCodeAt(i)
    hash = Math.imul(hash, 0x01000193)
  }
  return hash >>> 0
}

export const makers: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const items = data.items.filter((item) => item.id !== 2)
    const own = store(items)
    return { n: own.count(), b: own.named('b'), first: own.first('a'), none: own.first('q'), all: store(data.lines ?? []).count() }
  },
  ({ data }) => {
    const { items } = data
    const { sum, cheapSum } = priced(items)
    return { sum: sum(), cheap: cheapSum() }
  },
  async ({ data }) => {
    const failed: string[] = []
    try {
      data.done = await attempts({
        times: data.items.length,
        onFail: (text) => failed.push(text),
        async run(attempt) {
          return checked(data.items[data.items.length - attempt])
        },
      })
    } catch (error) {
      data.failure = (error as Error).message
    }
    data.failed = failed
    return data
  },
  async ({ data }) => {
    const names: string[] = []
    const done = await eachOf(data.items, {
      skip: 'a',
      onItem: async (item) => {
        names.push(item.name)
      },
    })
    const all = await eachOf(data.items, { async onItem(item) { names.unshift(`${item.id}`) } })
    return { all, done, names }
  },
  ({ data }) => ({
    keys: sortedKeys([...data.tags, ...data.tags]),
    down: data.items
      .map((item) => (BigInt(item.id) * 10n).toString())
      .sort((a, b) => Number(BigInt(b) - BigInt(a))),
  }),
  async ({ data }) => {
    const results = await Promise.allSettled(data.items.map((item) => checked(item)))
    for (const result of results) {
      if (result.status === 'rejected') throw result.reason
    }
    return { sum: results.map((result) => (result.status === 'fulfilled' ? result.value : 0)) }
  },
  async ({ data }) => {
    if (data.items.length > 1) throw await problem(data.name)
    return data
  },
  ({ data }) => {
    const bytes = Buffer.from(data.name)
    const both = Buffer.concat([Buffer.from([1, 2, 255]), bytes])
    return {
      hex: both.toString('hex'),
      size: both.length,
      third: both[2],
      none: both[99],
      part: both.subarray(1, 4).toString('hex'),
      end: both.slice(-2).toString('base64'),
      ascii: bytes.toString('ascii'),
      isTruck: bytes[0] === 0x78,
      letters: Array.from(bytes, (byte) => LETTERS[byte % LETTERS.length]).join(''),
    }
  },
  ({ data }) => ({
    mix: mix(data.name),
    zeros: Math.clz32(data.items.length),
    single: Math.fround(data.items[0].price + 0.1),
    letter: LETTERS[mix(data.name) % LETTERS.length],
    from: LETTERS.indexOf('Z'),
    note: NOTE.slice(0, 6 + data.items.length),
    isNote: data.name === NOTE,
  }),
]
