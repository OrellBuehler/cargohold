import type { CollectionBeforeChangeHook } from 'payload'
import { APIError } from 'payload'

import { count, nextNumber, seen } from './memory'

const WINDOW = 60_000
const MAX = 3

type Entry = { count: number; until: number }

const attempts = new Map<string, Entry>()
const hits = new Map<string, number[]>()
const cache = new Map([['b', { hits: 0, value: 'first' }]])
const totals: Record<string, number> = {}
const last: { names: string[]; name?: string } = { names: [] }
const queue: string[] = ['first']
let latest = null
let calls = 0
let isOpen = true
let label

const isLimited = (key: string): boolean => {
  const now = Date.now()
  const entry = attempts.get(key)
  if (!entry || entry.until < now) {
    attempts.set(key, { count: 1, until: now + WINDOW })
    return false
  }
  if (entry.count >= MAX) return true
  entry.count++
  return false
}

function remember(key: string, time: number) {
  const now = Date.now()
  const recent = (hits.get(key) ?? []).filter((own) => now - own < WINDOW)
  recent.push(time)
  hits.set(key, recent)
  return recent.length
}

function read(key: string) {
  const entry = cache.get(key)
  if (entry) {
    entry.hits += 1
    return entry.value
  }
  if (cache.size >= 2) cache.delete(cache.keys().next().value)
  cache.set(key, { hits: 0, value: `${key}!` })
  return null
}

export const kept: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    calls += 1
    data.calls = calls
    data.number = nextNumber()
    data.count = count
    return data
  },
  ({ data }) => ({
    limited: data.items.map(({ name }) => isLimited(name)),
    size: attempts.size,
    keys: [...attempts.keys()],
  }),
  ({ data }) => {
    if (isLimited(data.name)) throw new APIError('Too many requests', 429)
    return { count: attempts.get(data.name)?.count }
  },
  ({ data }) => ({ recent: data.items.map(({ name }) => remember(name, Date.now())) }),
  ({ data }) => {
    const values = data.items.map(({ name }) => read(name))
    return { values, hits: [...cache.values()].map((entry) => entry.hits) }
  },
  ({ data }) => {
    for (const { name, quantity } of data.items) {
      totals[name] = (totals[name] ?? 0) + (quantity ?? 1)
    }
    if ('é' in totals) delete totals.é
    return { totals: { ...totals }, names: Object.keys(totals) }
  },
  ({ data }) => {
    const before = last.name
    last.name = data.name
    last.names.push(data.name)
    if (last.names.length > 2) last.names.shift()
    return { before, now: last.name, names: last.names }
  },
  ({ data }) => {
    queue.push(...data.tags)
    const done: string[] = []
    while (queue.length > 2) {
      done.push(queue.shift())
    }
    return { done, left: queue.length }
  },
  ({ data }) => {
    const previous = latest
    latest = data.items[0]
    isOpen = !isOpen
    label ??= data.name
    return { previous, latest, isOpen, label }
  },
  ({ data }) => {
    const isNew = !seen.has(data.name)
    seen.add(data.name)
    for (const name of seen) {
      if (name.length > 5) seen.delete(name)
    }
    return { isNew, all: Array.from(seen), size: seen.size }
  },
  ({ data }) => {
    for (const [key, entry] of attempts) {
      if (entry.count > 1) attempts.delete(key)
    }
    attempts.forEach((entry, key) => {
      if (key === data.name) attempts.delete(key)
    })
    return { left: attempts.size }
  },
  () => {
    const all = [...hits.entries()].map(([key, times]) => `${key}: ${times.length}`)
    hits.clear()
    calls = 0
    return { all, size: hits.size }
  },
]
