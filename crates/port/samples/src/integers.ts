import { createHash } from 'node:crypto'
import type { CollectionBeforeChangeHook } from 'payload'

const BILLION = BigInt(1_000_000_000)
const LARGEST = 2n ** 63n - 1n
const LIMITS = { low: -5n, most: Infinity }

const checksum = (text: string) => {
  let sum = 1469598103934665603n
  for (let at = 0; at < text.length; at++) {
    sum ^= BigInt(text.charCodeAt(at))
    sum = BigInt.asUintN(64, sum * 1099511628211n)
  }
  return sum
}

const lockOf = (space: number, name: string) => {
  const digest = createHash('sha256').update(`${space}:${name}`).digest()
  return digest.readBigInt64BE(0)
}

const between = (value: bigint, low: bigint, high = LARGEST) =>
  value < low ? low : value > high ? high - 1n : value

const parsed = (value: unknown) => {
  try {
    return BigInt(value as string)
  } catch (error) {
    return (error as Error).name === 'SyntaxError' ? -1n : 0n
  }
}

export const integers: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.key = (BigInt(5) * BILLION + BigInt(data.items.length)).toString()
    data.sum = checksum(data.name).toString(16)
    data.signed = BigInt.asIntN(64, checksum(data.name)).toString()
    data.lock = `${lockOf(7, data.name)}`
    data.text = 'lock ' + lockOf(data.items.length, data.name)
    return data
  },
  ({ data }) => {
    const count = BigInt(data.items.length)
    data.isMany = count > 1
    data.isOne = count === 1n
    data.isNumber = (count as unknown) === data.items.length
    data.hasSome = count ? 'some' : 'none'
    data.hasNone = !count
    data.kind = typeof count
    data.most = LIMITS.most > data.items.length
    return data
  },
  ({ data }) => {
    const price = BigInt(Math.trunc(data.items[0].price)) - 3n
    data.half = String(price / 2n)
    data.rest = (price % 2n).toString()
    data.power = `${price ** 3n}!`
    data.minus = (-price).toString()
    data.not = String(~price)
    data.left = String(price << 70n)
    data.right = String(price >> 1n)
    data.bits = String((price & 6n) | 8n)
    data.number = Number(price * BILLION) / 4
    data.low = between(price, LIMITS.low).toString()
    data.high = between(price, -1n, 5n).toString()
    return data
  },
  ({ data }) => {
    data.parsed = data.items.map((item: { id: unknown }) => parsed(item.id).toString())
    data.empty = parsed('').toString()
    data.hex = parsed(' 0xff ').toString()
    data.isTrue = parsed(true).toString()
    data.isWrong = parsed(`${data.name}1.5`).toString()
    data.isMissing = parsed(undefined).toString()
    return data
  },
  ({ data }) => {
    data.share = String(100n / BigInt(data.items.length - 1))
    return data
  },
  ({ data }) => {
    data.whole = String(BigInt(data.items[0].price))
    return data
  },
  ({ data }) => {
    const bytes = createHash('md5').update(data.name).digest()
    data.first = bytes.readUInt32BE(0)
    data.second = bytes.readInt16LE(data.items.length)
    data.third = bytes.readBigUInt64LE(4).toString()
    data.fourth = bytes.readInt32LE()
    return data
  },
  ({ data }) => {
    data.outside = createHash('md5').update(data.name).digest().readBigInt64BE(data.items.length * 3).toString()
    return data
  },
  ({ data }) => {
    let total = 0n
    let longest = 0n
    for (const item of data.items) {
      const length = BigInt(String(item.name ?? '').length)
      total += length * 10n
      if (length > longest) longest = length
    }
    data.total = Number(total)
    data.longest = longest.toString()
    return data
  },
]
