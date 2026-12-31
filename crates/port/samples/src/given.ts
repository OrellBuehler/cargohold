import type { CollectionBeforeChangeHook } from 'payload'
import { createHash, createHmac, randomBytes } from 'node:crypto'

export const groupBy = <T>(items: T[], key: (item: T) => string) => {
  const groups: Record<string, T[]> = {}
  for (const item of items) {
    const own = key(item)
    ;(groups[own] ??= []).push(item)
  }
  return groups
}

const sortBy = (items, ...keys: string[]) =>
  [...items].sort((a, b) => {
    for (const key of keys) {
      if (a[key] < b[key]) return -1
      if (a[key] > b[key]) return 1
    }
    return 0
  })

export async function retry<T>(work: (attempt: number) => Promise<T>, attempts = 3) {
  let lastError: unknown
  for (let attempt = 1; attempt <= attempts; attempt++) {
    try {
      return await work(attempt)
    } catch (error) {
      lastError = error
    }
  }
  throw lastError
}

const compute = (value, work: (value: number) => number) => (value == null ? null : work(value))

const remember = (data, token: string) => {
  data.token = token
  data.link = `https://example.com/${token}`
}
const twice = (text: string) => `${text}-${text}`
const isTwice = (text: string) => text.split('-')[0] === text.split('-')[1]
const sizeOf = (item) => `${item.zip}x${item.height}x${item.city}`

const cellsOf = (line: string) => {
  const cells: string[] = []
  let cell = ''
  let quoted = false
  for (const letter of line) {
    if (letter === '"') quoted = !quoted
    else if (letter === ';' && !quoted) {
      cells.push(cell.trim())
      cell = ''
    } else cell += letter
  }
  cells.push(cell.trim())
  return cells
}

const check = async (count: number) => {
  if (count > 2) throw new Error(`Too many: ${count}`)
  return `ok ${count}`
}

const label = (text = 'none', size: null | number = 2) => `${text}:${size}`
const dayOf = (from = new Date(0)) => from.toISOString().slice(0, 10)

export const given: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.byName = groupBy(data.items, (item) => item.name)
    data.byPrice = groupBy(data.items, ({ price }) => (price > 2 ? 'high' : 'low'))
    data.names = Object.keys(data.byName)
    return data
  },
  ({ data }) => {
    data.half = compute(data.vat, (value) => value / 2)
    data.total = compute(data.items.length, (value) => value * data.items[0].price)
    return data
  },
  async ({ data }) => {
    data.checked = await retry(() => check(data.items.length))
    return data
  },
  async ({ data }) => {
    data.attempts = 0
    try {
      data.done = await retry(async (attempt) => {
        if (attempt < data.items.length) throw new Error(`failed ${attempt}`)
        return attempt
      }, 2)
    } catch (error) {
      data.failure = error.message
    }
    return data
  },
  ({ data }) => {
    data.text = data.missing?.toString().trim() ?? 'none'
    data.name = data.name?.toString().trim() ?? 'none'
    data.price = data.items[0].price?.toFixed(1)
    data.quantity = data.items[1]?.quantity?.toFixed(1)
    data.at = data.missing?.indexOf('a')
    return data
  },
  ({ data }) => {
    data.isFull = data.items.map((item) => item.price >= (item.quantity ?? Infinity))
    data.start = new Date(data.start).toUTCString()
    return data
  },
  ({ data }) => {
    data.md5 = createHash('md5').update(data.name).digest('hex')
    data.sha1 = createHash('sha1').update(data.name).digest('base64')
    data.signed = createHmac('sha1', 'secret').update(data.name).digest('base64url')
    return data
  },
  async ({ data }) => {
    data.kind = await check(data.items.length)
      .then((text) => text.toUpperCase())
      .catch(() => 'many')
    return data
  },
  ({ data }) => {
    data.sorted = sortBy(data.items, 'name', 'price').map((item) => item.name)
    return data
  },
  ({ data }) => {
    data.cells = cellsOf(`${data.name};"a;b" ;ü😀`)
    data.letters = []
    for (const letter of data.name) data.letters.unshift(letter)
    return data
  },
  async ({ data }) => {
    data.key = await check(data.items.length).catch(() => 'many')
    data.day = new Date(`2026-0${data.items.length}-31T00:00:00Z`).toISOString()
    data.wrong = new Date(`2026-1${data.items.length}-01T00:00:00Z`).toISOString()
    return data
  },
  ({ data }) => {
    remember(data, randomBytes(8).toString('hex'))
    data.isSame = data.link.endsWith(data.token) && isTwice(twice(randomBytes(8).toString('hex')))
    data.size = sizeOf({ ...data.address, height: 5 })
    delete data.link
    delete data.token
    return data
  },
  async ({ data }) => {
    const own = { ...data, vat: data.vat || null }
    const { missing = 2, password = data.name, tags = [], vat = 5, zip = await check(1) } = own
    return { label: label(own.password, own.vat), missing, password, tags: tags.length, vat, zip }
  },
  ({ data }) => {
    data.day = dayOf(data.vat ? new Date(data.start) : undefined)
    data.labels = data.items.map(({ isMain = false, quantity = null }) => label(String(isMain), quantity))
    return data
  },
  async ({ data }) => {
    const { count = data.items.length, half = count / 2, last = data.items.at(-1).name } = data
    const { left = await check(count > 2 ? 1 : count) } = data
    data.items.pop()
    data.name = 'new'
    return { count, half, last, left, now: data.items.length, twice: [left, left] }
  },
  ({ data }) => {
    const seen = new Map()
    const mark = (size: number, name: string) => {
      seen.set(name, size)
      return size
    }
    const grow = (count: number, names: string) => {
      data.items.push({ name: 'new' })
      return `${names}:${count}`
    }
    const rename = (own, keys: string[]) => {
      data.items[0].isNew = true
      return [...keys, Object.keys(own).length]
    }
    return {
      grown: grow(data.items.length, data.items.map((item) => item.name).join()),
      keys: rename(data.items[0], Object.keys(data.items[0])),
      sizes: data.items.map((item) => mark(seen.size, item.name)),
    }
  },
]
