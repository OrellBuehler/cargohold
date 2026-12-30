import { createHash, createHmac } from 'node:crypto'

import type { CollectionBeforeChangeHook } from 'payload'

const RULES = {
  hidden: new Set(['b', 'z']),
  labels: new Map([['a', 'First'], ['b', 'Second']]),
  word: /[a-z]+/i,
}
const FORMS: Record<string, (text: string) => string> = {
  long: (text) => text.padEnd(12, '.'),
  loud: (text) => text.toUpperCase(),
  b: (text) => text.toLowerCase(),
  x: (text) => text + text,
}

const digestOf = (parts: string[]) => {
  const hash = createHash('sha256')
  for (const part of parts) hash.update(part)
  return hash.digest('hex')
}

const spaced = (whole: string) => ` ${whole} `

const makeCounter = (prefix: string) => ({
  first: () => `${prefix}-1`,
  of: (at: number) => `${prefix}-${at}`,
})

export const texts: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.digest = digestOf(data.tags)
    const hash = createHash('sha256').update(data.name).update('\n')
    if (data.tags.length) hash.update(data.tags[0])
    data.short = hash.digest('base64url').slice(0, 12)
    const signed = createHmac('sha256', 'key')
    signed.update(data.name)
    data.signed = signed.digest('hex')
    return data
  },
  ({ data }) => {
    data.at = data.name.search(/\s|x$/)
    data.head = data.at === -1 ? data.name : data.name.slice(0, data.at)
    data.places = data.tags.map((tag) => tag.search(RULES.word))
    return data
  },
  ({ data }) => {
    const names: string[] = []
    data.text = 'Dear {name}, {kind} and {vat} for {name}'.replace(/\{(\w+)\}/g, (whole, key: string) => {
      names.push(key)
      const value = data[key]
      if (value === undefined) return whole
      return String(value).trim()
    })
    data.names = names
    data.wide = data.name.replace(/l+/g, spaced)
    data.first = data.name.replace(/(\w)(\w)/, (_, one: string, two: string) => {
      const both = two + one
      return both === one + two ? both : `<${both}>`
    })
    data.kept = 'a-b-c'.replaceAll('-', () => '$&')
    return data
  },
  ({ data }) => {
    data.shown = data.tags.filter((tag) => !RULES.hidden.has(tag))
    data.labels = data.items.map((item) => RULES.labels.get(item.name) ?? item.name)
    const form = FORMS[data.items.length > 1 ? 'long' : 'loud']
    data.formed = form(data.name)
    const named = FORMS[data.name] ?? null
    data.named = named ? named('a') : null
    const other = FORMS[data.items[0].name]
    data.hasOther = typeof other === 'function' || other !== undefined || !!other
    return data
  },
  ({ data }) => {
    data.kinds = [data, data.tags, data.name, data.vat ?? 1, ['a'].length > 0].map(
      (value) => value.constructor.name,
    )
    data.plain = [data, data.tags, data.content].map((value) => value.constructor === Object)
    data.isBare = Object.getPrototypeOf(data.content) === Object.prototype
    return data
  },
  ({ data }) => {
    const prefix = `${data.name}!`
    const counter = makeCounter(prefix)
    data.first = counter.first()
    data.others = data.items.map((_, at) => counter.of(at + 2))
    return data
  },
  ({ data }) => {
    data.large = data.name.toLocaleUpperCase('de-CH')
    data.small = 'IÄÖ'.toLocaleLowerCase('en')
    const [one, two] = ['name', 'vat'] as const
    data.pair = `${data[one]}/${data[two]}`
    data[`own_${data.items.length}`] = 'x'.repeat(data.items.length)
    data.letter = data.name[data.name.length - 1] ?? null
    data.last = data.items[data.items.length - 1].name
    return data
  },
]
