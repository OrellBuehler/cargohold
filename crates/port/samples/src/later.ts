import type { CollectionBeforeChangeHook } from 'payload'
import { APIError, ValidationError } from 'payload'

const minutes = new Map([
  ['a', 30],
  ['b', 90],
])
const known = new Set(['a', 'b', 'xyz'])
const units = { b: 1, kb: 1024 }

class TooMuch extends Error {
  status: number
  constructor(
    readonly most: number,
    options?: { status?: number },
  ) {
    super(`At most ${most}`)
    this.name = 'TooMuch'
    this.status = options?.status ?? 409
  }
}

class Closed extends APIError {
  constructor(name = 'nobody') {
    super(`Closed for ${name}`, 422, { name }, true)
  }
}

const check = (count: number) => {
  if (count > 2) throw new TooMuch(2, count > 4 ? { status: 413 } : undefined)
  return count
}

export const later: CollectionBeforeChangeHook[] = [
  ({ data }) => ({
    times: data.items.map(({ name }) => minutes.get(name) ?? 60),
    known: data.items.filter(({ name }) => known.has(name)).length,
    all: [...minutes.keys(), ...known],
    size: units.kb * minutes.size,
  }),
  ({ data }) => ({ count: check(data.items.length) }),
  ({ data }) => {
    try {
      check(data.items.length)
    } catch (error) {
      return { name: (error as Error).name, own: error instanceof TooMuch }
    }
    return { name: null }
  },
  ({ data }) => {
    if (!data.vat) throw new Closed(data.name || undefined)
    return data
  },
  ({ data }) => {
    const errors: { message: string; path: string }[] = []
    if (!data.name) errors.push({ message: 'Required', path: 'name' })
    data.items.forEach((item, index) => {
      if (!(item.price > 0)) errors.push({ message: 'Too cheap', path: `items.${index}.price` })
    })
    if (errors.length > 0) throw new ValidationError({ collection: 'later', errors })
    return data
  },
  ({ data }) => {
    const url = new URL('/search?page=2&tag=x#top', 'https://example.com:8080/shop/')
    for (const tag of data.tags) {
      url.searchParams.append('tag', tag)
    }
    url.searchParams.set('name', data.name)
    url.searchParams.delete('page')
    return {
      href: url.href,
      host: url.host,
      path: url.pathname,
      port: url.port,
      search: url.search,
      hash: url.hash,
      origin: url.origin,
      name: url.searchParams.get('name'),
      none: url.searchParams.get('none'),
      isOwn: url.hostname === 'example.com',
    }
  },
  ({ data }) => {
    const url = new URL(`https://example.com/${data.name}`)
    url.pathname = `/a/${data.tags.join('/')}`
    url.hash = data.name
    url.search = ''
    return { url: url.toString(), text: `${url}`, isKnown: URL.canParse(data.name) }
  },
  ({ data }) => {
    try {
      return { host: new URL(data.name).hostname }
    } catch {
      return { host: null }
    }
  },
  ({ data }) => ({
    codes: data.items.map(
      ({ price, id }) => `${(price * 100).toString(16)}-${Number(id).toString(2)}`,
    ),
    half: (0.1 + data.items.length).toString(36),
    count: `${data.items.length}`,
    keys: data.items.map((_, index) => `${index}`),
  }),
  ({ data }) => {
    const day = new Date(data.start)
    const next = new Date(day)
    next.setUTCMonth(next.getUTCMonth() + 1, 1)
    return {
      days: Math.round((next.getTime() - day.getTime()) / 86_400_000),
      isEven: !(day.getUTCDate() & 1),
    }
  },
]
