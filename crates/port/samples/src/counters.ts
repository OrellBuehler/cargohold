import type { CollectionBeforeChangeHook } from 'payload'

type Entry = { count: number; names?: string[]; until?: number }

const entries = new Map<string, Entry>()
const buckets = new Map<string, { left: number; names: string[] }>()
const recent = new Map<string, number[]>()
const byName: Record<string, Entry> = {}
const timers = new Map<string, ReturnType<typeof setTimeout>>()
const fired: string[] = []
let timer: ReturnType<typeof setTimeout> | undefined

const pause = (time: number) => new Promise((resolve) => setTimeout(resolve, time))

const take = (key: string): boolean => {
  const bucket = buckets.get(key) ?? { left: 2, names: [] }
  bucket.left -= 1
  bucket.names.push(key)
  buckets.set(key, bucket)
  return bucket.left >= 0
}

const isAllowed = (key: string): boolean => {
  const now = Date.now()
  const times = (recent.get(key) ?? []).filter((time) => now - time < 60_000)
  if (times.length >= 2) return false
  times.push(now)
  recent.set(key, times)
  return true
}

export const counters: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    let entry = entries.get(data.name)
    if (!entry) {
      entry = { count: 0, names: [] }
      entries.set(data.name, entry)
    }
    entry.count++
    entry.names?.push(data.tags[0])
    return { count: entry.count, all: [...entries.values()] }
  },
  ({ data }) => {
    let entry = entries.get(data.name)
    if (!entry || entry.count > 1) {
      entry = { count: 10 }
      entries.set(data.name, entry)
    }
    entry.count += data.tags.length
    return { entry, kept: entries.get(data.name)?.count }
  },
  ({ data }) => ({ isAllowed: take(data.name), again: take('x'), left: buckets.get('x')?.left }),
  ({ data }) => ({ first: isAllowed(data.name), others: data.tags.map((tag) => isAllowed(tag)) }),
  ({ data }) => {
    for (const { name, price } of data.items) {
      let entry = byName[name]
      if (!entry) entry = byName[name] = { count: 0 }
      entry.count += price
    }
    return { ...byName }
  },
  ({ data }) => {
    const groups = new Map<string, { names: string[]; total: number }>()
    for (const { name, price } of data.items) {
      let group = groups.get(name)
      if (!group) {
        group = { names: [], total: 0 }
        groups.set(name, group)
      }
      group.total += price
      group.names.push(name)
    }
    return { groups: Object.fromEntries(groups) }
  },
  ({ data }) => {
    const lengths = new Map<number, string[]>()
    for (const tag of data.tags) {
      const same = lengths.get(tag.length) || []
      same.push(tag)
      lengths.set(tag.length, same)
    }
    return { lengths: [...lengths.entries()] }
  },
  ({ data }) => {
    const kept = data.items.filter(({ price }) => price > 0)
    kept.push({ name: 'new' })
    return { count: data.items.length, kept: kept.length }
  },
  async ({ data }) => {
    for (const tag of [...data.tags, ...data.tags]) {
      clearTimeout(timers.get(tag))
      timers.set(
        tag,
        setTimeout(() => {
          timers.delete(tag)
          fired.push(tag)
        }, 1),
      )
    }
    await pause(20)
    const names = fired.splice(0)
    return { left: timers.size, names: names.sort() }
  },
  async ({ data }) => {
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => {
      fired.push(data.name)
    }, 5)
    if (data.name) clearTimeout(timer)
    await pause(20)
    return { names: fired.splice(0) }
  },
  async ({ data }) => {
    const every = setInterval(() => {
      fired.push(data.name)
    }, 2)
    await pause(60)
    clearInterval(every)
    const { length } = fired
    fired.length = 0
    return { isRepeated: length > 2 }
  },
]
