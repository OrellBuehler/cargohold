import path, { basename } from 'node:path'
import type { CollectionBeforeChangeHook } from 'payload'

const parsed = (address: string): URL | null => {
  try {
    return new URL(address)
  } catch {
    return null
  }
}

const isOwn = (url: URL): boolean => url.hostname === 'example.com' && url.searchParams.has('v')

const without = (address: string, names: string[]): URL => {
  const url = new URL(address)
  for (const name of names) url.searchParams.delete(name)
  return url
}

export const addresses: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    let url: URL
    try {
      url = new URL(data.name || 'https://example.com/a?list=1')
    } catch {
      data.problem = 'Not an address'
      return data
    }
    data.host = url.hostname
    data.hasList = url.searchParams.has('list')
    data.isFirst = url.searchParams.has('list', '1')
    return data
  },
  ({ data }) => {
    let url
    try {
      url = new URL(`https://${data.name}`)
    } catch (error) {
      data.problem = `${(error as Error).name}: ${data.name.length}`
      return data
    }
    data.host = url.host
    return data
  },
  ({ data }) => {
    const url = parsed(data.name ? data.name : `http://localhost:3000/${data.tags.length}#end`)
    if (!url) {
      data.problem = 'Not an address'
      return data
    }
    data.port = url.port
    data.end = url.hash
    data.isOwn = isOwn(url)
    return data
  },
  ({ data }) => {
    const url = data.tags.length > 2 ? new URL(`https://example.com/?v=${data.tags[2]}`) : null
    data.tag = url?.searchParams.get('v')
    data.path = url?.pathname ?? 'none'
    data.isLong = url !== null && url.href.length > 25
    return data
  },
  ({ data }) => {
    let last: URL | null = null
    for (const tag of data.tags) {
      if (URL.canParse(`https://${tag}.example.com`)) last = new URL(`https://${tag}.example.com/${tag}`)
    }
    data.last = last ? last.href : 'none'
    data.lastHost = last?.hostname
    return data
  },
  ({ data }) => {
    const url = without(`https://example.com/?a=1&b=${data.items.length}&a=2&c`, ['a', 'c'])
    if (!url.searchParams.has('d')) url.searchParams.set('d', data.name)
    data.address = url.toString()
    return data
  },
  ({ data }) => {
    data.isEqual = !data.name === data.items.length > 0
    data.isText = !data.name === (data.name as unknown)
    return data
  },
  ({ data }) => {
    const file = `/files/${data.name}/${data.tags[0]}.tar.gz`
    data.file = basename(file)
    data.stem = path.basename(file, path.extname(file))
    data.folder = path.dirname(file)
    data.joined = path.posix.join('/files', data.name, '..', './x', data.tags[0] ?? '')
    return data
  },
  ({ data }) => {
    data.name = path.basename(data.password)
    return data
  },
  ({ data }) => {
    const encoded = encodeURIComponent(`${data.name}/%?`)
    data.decoded = decodeURIComponent(encoded)
    data.partly = decodeURI(encoded)
    data.whole = encodeURI(`https://example.com/${data.name} b?x=%`)
    return data
  },
  ({ data }) => {
    data.decoded = decodeURIComponent(`${data.name}%`)
    return data
  },
  ({ data }) => {
    data.at = Date.parse(data.start)
    data.isMissing = Number.isNaN(Date.parse(data.password))
    data.year = Date.parse(data.items.length)
    data.isSafe = Number.isSafeInteger(data.items[0].price)
    data.isLarge = Number.isSafeInteger(2 ** 53)
    data.lower = data.name.toLocaleLowerCase('de-CH')
    data.upper = data.name.toLocaleUpperCase('en')
    return data
  },
]
