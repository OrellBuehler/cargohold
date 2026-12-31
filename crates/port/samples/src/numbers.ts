import type { CollectionBeforeChangeHook } from 'payload'

const toNumber = (text) => Number(text)
const isBetween = (value, low, high) => value >= low && value <= high
const sum = (list) => list.reduce((all, value) => all + value, 0)

const parseTime = (text) => {
  const [hour, minute] = text.split(':').map(Number)
  return { hour, minute }
}

const minutesOf = (time) => {
  const [hour, minute] = time.split(':').map(Number)
  if (isNaN(hour) || isNaN(minute)) return null
  return hour * 60 + minute
}

const times = ['12:30', 'ab:cd', '7', '7:', '25:10']

export const numbers: CollectionBeforeChangeHook[] = [
  () => ({ minutes: times.map(minutesOf) }),
  () => {
    const found = []
    for (const time of times) {
      const [hour, minute] = time.split(':').map((part) => parseInt(part, 10))
      found.push({
        sum: hour + minute,
        isWhole: Number.isInteger(hour),
        isHour: hour >= 0 && hour < 24,
        isShort: minute === undefined,
        text: `${hour}h`,
        kind: typeof hour,
        filled: [hour ?? 5, minute ?? 5, hour || 6],
      })
    }
    return { found }
  },
  () => {
    const found = []
    for (const time of times) {
      const [hour = 0, minute = 0] = time.split(':').map(Number)
      found.push({ hour, minute, sum: hour + minute, isHour: isBetween(hour, 0, 23) })
    }
    const { hour, minute } = parseTime('ab:10')
    return { found, isBad: Number.isNaN(hour), next: minute + 1, isLate: !(hour >= 0) }
  },
  ({ data }) => {
    const words = data.name.split(' ')
    return {
      finite: words.map((word) => parseFloat(word)).filter(Number.isFinite),
      known: data.tags.map(Number).filter((tag) => !isNaN(tag)),
      isAnyBad: data.tags.map(Number).some(isNaN),
      areWhole: data.tags.map(Number).every(Number.isInteger),
      set: data.tags.map((tag) => Number(tag.trim())).filter(Boolean),
      same: data.tags.map(toNumber).filter((tag) => tag === tag).length,
    }
  },
  ({ data }) => {
    const prices = data.items.map((item) => item.price * item.quantity)
    let total = 0
    for (const price of prices) {
      if (Number.isNaN(price)) continue
      total += price
    }
    return { total, all: sum(prices), most: Math.max(...prices), big: prices.filter((own) => own > 2) }
  },
  ({ data }) => {
    const state = { sum: 0, count: 0 }
    let total = 0
    for (const item of data.items) {
      state.sum += Number(item.quantity)
      state.count++
      total += item.price * item.quantity
    }
    const isBad = [isNaN(state.sum), isNaN(total)]
    return { ...state, average: state.sum / state.count, total, isBad }
  },
  ({ data }) => {
    data.vat = Number(data.name)
    let size = data.name
    size = Number(size)
    if (isNaN(size)) size = -1
    const own = { size: Number(data.name), other: parseFloat(data.start) }
    return {
      isBad: Number.isNaN(data.vat),
      size,
      own,
      sizes: [own.size || 5, own.size ?? 5, isNaN(own.size), isNaN(own.other)],
    }
  },
  ({ data }) => {
    const counts = new Map()
    const byName = {}
    for (const item of data.items) {
      counts.set(item.id, parseInt(item.name))
      byName[item.name] = Number(item.names?.[0])
    }
    const first = counts.get(1)
    return {
      isBad: Number.isNaN(first),
      first: first ?? 'none',
      bad: Object.keys(byName).filter((name) => isNaN(byName[name])),
    }
  },
  ({ data }) => {
    let lowest = Infinity
    let highest = -Infinity
    let least = Number.POSITIVE_INFINITY
    let name = null
    for (const item of data.items) {
      if (item.price < lowest) lowest = item.price
      if (item.price > highest) {
        highest = item.price
        name = item.name
      }
      least = Math.min(least, item.price)
    }
    return {
      lowest: lowest === Infinity ? null : lowest,
      highest: Number.isFinite(highest) ? highest : 0,
      least,
      name,
      range: highest - lowest,
    }
  },
  ({ data }) => {
    const least = data.items.reduce((least, item) => Math.min(least, item.price), Infinity)
    const byName = {}
    for (const item of data.items) {
      byName[item.name] = Math.max(item.price ?? -Infinity, 1)
    }
    const order = [...data.items].sort(
      (a, b) => (a.quantity ?? Infinity) - (b.quantity ?? Infinity),
    )
    return { least, byName, order: order.map((item) => item.name) }
  },
]
