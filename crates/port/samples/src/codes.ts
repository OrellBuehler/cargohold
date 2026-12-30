import { createHash, createHmac } from 'node:crypto'
import type { CollectionBeforeChangeHook } from 'payload'

const PREFIX = 'Tr'

export const codes: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.hash = createHash('sha256').update(data.name).digest('hex')
    data.short = createHash('sha512').update(`${data.name}-${data.vat}`).digest('base64').slice(0, 12)
    data.signature = createHmac('sha256', 'secret').update(JSON.stringify(data.items)).digest('base64url')
    return data
  },
  ({ data }) => {
    data.text = JSON.stringify(data.items, null, 2)
    data.tabs = JSON.stringify({ name: data.name, tags: data.tags, empty: [], none: {} }, null, '\t')
    return data
  },
  ({ data }) => {
    data.code = data.name.charCodeAt(0) + data.name.length
    data.next = String.fromCharCode(data.name.charCodeAt(0) + 1, 66)
    data.point = data.name.codePointAt(1)
    data.trimmed = `[${`  ${data.name} `.trimStart()}|${`  ${data.name} `.trimEnd()}]`
    return data
  },
  ({ data }) => {
    let hash = 0
    for (let i = 0; i < data.name.length; i++) {
      hash = (hash << 5) - hash + data.name.charCodeAt(i)
      hash |= 0
    }
    data.color = `hsl(${Math.abs(hash) % 360}, 70%, 50%)`
    return data
  },
  ({ data }) => {
    const { price, quantity } = data.items[0]
    data.distance = Math.round(Math.hypot(price, quantity) * 1000) / 1000
    data.angle = Math.sign(quantity - 2) * Math.pow(price, 2)
    data.size = Math.floor(Math.log2(quantity + 5)) + Math.trunc(price * Math.PI)
    return data
  },
  ({ data }) => {
    const query = new URLSearchParams({ name: data.name, page: '2' })
    query.append('tag', 'a b')
    query.append('tag', 'ü')
    data.query = query.toString()
    data.tags = query.getAll('tag')
    data.all = Object.fromEntries(query.entries())
    data.hasPage = query.has('page')
    return data
  },
  ({ data }) => {
    data.rest = data.name.slice(PREFIX.length)
    data.padded = data.name.padEnd(PREFIX.length + 20, '.')
    data.size = `${PREFIX}ü 🚚`.length
    data.letters = [PREFIX[0], PREFIX.at(-1), ...PREFIX]
    return data
  },
]
