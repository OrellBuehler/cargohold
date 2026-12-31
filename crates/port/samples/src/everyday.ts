import type { CollectionBeforeChangeHook } from 'payload'

const rounded = (value, places = 2) =>
  Math.round((value + Number.EPSILON) * 10 ** places) / 10 ** places
const uniqueBy = (list, key) => {
  const seen = new Set()
  return list.filter((item) => !seen.has(item[key]) && seen.add(item[key]))
}

export const everyday: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    let current = data.items
    const previous = current
    current = [...current, { id: 5 }]
    data.before = previous.length
    data.after = current.length
    return data
  },
  ({ data }) => {
    let node = data.content.root
    let depth = 0
    while (node && node.children && node.children.length) {
      const next = node.children[0]
      node = next
      depth++
    }
    data.depth = depth
    return data
  },
  ({ data }) => {
    const queue = [data.content.root]
    const types = []
    while (queue.length > 0) {
      const node = queue.shift()
      types.push(node.type)
      if (node.children) queue.push(...node.children)
    }
    data.types = types
    return data
  },
  ({ data }) => {
    const queue = [data.content.root]
    const types = []
    for (let i = 0; i < queue.length; i++) {
      types.push(queue[i].type)
      for (const child of queue[i].children ?? []) queue.push(child)
    }
    data.types = types
    return data
  },
  ({ data }) => {
    const groups = {}
    data.items.forEach((item) => {
      const key = item.name
      if (!groups[key]) groups[key] = []
      groups[key].push(item.id)
    })
    data.groups = groups
    return data
  },
  ({ data }) => {
    const groups = {}
    for (const item of data.items) {
      groups[item.name] ??= { count: 0, ids: [] }
      groups[item.name].count += 1
      groups[item.name].ids.push(item.id)
    }
    data.groups = Object.values(groups)
    return data
  },
  ({ data }) => {
    const groups = data.items.reduce((acc, item) => {
      const key = String(item.id)
      if (!acc[key]) {
        acc[key] = []
      }
      acc[key].push(item.name)
      return acc
    }, {})
    data.groups = groups
    return data
  },
  ({ data }) => {
    const { tags = [], items } = data
    const [first, second = 'none', ...others] = tags
    data.summary = { first, second, others, count: items?.length ?? 0 }
    return data
  },
  ({ data }) => {
    for (let i = data.items.length - 1; i >= 0; i--) {
      if (data.items[i].price === 0) data.items.splice(i, 1)
    }
    data.left = data.items.length
    return data
  },
  ({ data }) => {
    let text = ''
    for (let i = 0; i < data.tags.length; i += 2) {
      text += data.tags[i]
    }
    data.text = text
    return data
  },
  ({ data }) => {
    const swap = [...data.tags]
    if (swap.length > 1) {
      const last = swap[swap.length - 1]
      swap[swap.length - 1] = swap[0]
      swap[0] = last
    }
    data.swapped = swap
    return data
  },
  ({ data }) => {
    let [a, b] = [1, 2]
    ;[a, b] = [b, a]
    data.pair = [a, b]
    return data
  },
  ({ data }) => {
    const slug = data.name
      .toString()
      .normalize('NFD')
      .replace(/[\u0300-\u036f]/g, '')
      .toLowerCase()
      .trim()
      .replace(/\s+/g, '-')
      .replace(/[^\w-]+/g, '')
      .replace(/--+/g, '-')
    data.slug = slug
    return data
  },
  ({ data }) => {
    const total = data.items.reduce((sum, item) => {
      const quantity = item.quantity || 1
      if (item.isMain) return sum
      return sum + item.price * quantity
    }, 0)
    data.total = Math.round(total * 100) / 100
    return data
  },
  ({ data }) => {
    const min = Math.min(...data.items.map((item) => item.price))
    const max = Math.max(...data.items.map((item) => item.price), 5)
    data.range = `${min} - ${max}`
    return data
  },
  ({ data }) => {
    const byId = new Map(data.items.map((item) => [item.id, item]))
    data.found = byId.get(1)?.name ?? 'nothing'
    data.ids = [...byId.keys()]
    data.size = byId.size
    return data
  },
  ({ data }) => {
    const unique = [...new Set(data.items.map(({ id }) => id))]
    data.unique = unique.sort((a, b) => a - b)
    data.has = unique.includes(1)
    return data
  },
  ({ data }) => {
    const parts = (data.name || '').split(' ')
    data.initials = parts
      .map((part) => part[0]?.toUpperCase())
      .filter(Boolean)
      .join('')
    data.last = parts.pop()
    data.rest = parts.length
    return data
  },
  ({ data }) => {
    const clean = Object.fromEntries(
      Object.entries(data.items[0]).filter(([key, value]) => value !== null && key !== 'names'),
    )
    data.clean = clean
    return data
  },
  ({ data }) => {
    const clean = Object.keys(data.items[0])
      .filter((key) => !['names', 'id'].includes(key))
      .reduce((result, key) => {
        result[key] = data.items[0][key]
        return result
      }, {})
    data.clean = clean
    return data
  },
  ({ data }) => {
    switch (typeof data.items[0].id) {
      case 'string':
        data.kind = 'text'
        break
      case 'number': {
        data.kind = data.items[0].id > 0 ? 'positive' : 'zero'
        break
      }
      default:
        data.kind = 'other'
    }
    return data
  },
  ({ data }) => {
    data.items = data.items.map((item, index) => ({
      ...item,
      position: index + 1,
      isLast: index === data.items.length - 1,
    }))
    return data
  },
  ({ data }) => {
    data.items = data.items.filter(
      (item, index, all) => all.findIndex((other) => other.name === item.name) === index,
    )
    return data
  },
  ({ data }) => {
    const index = data.items.findIndex((item) => item.isMain)
    if (index > -1) {
      const [main] = data.items.splice(index, 1)
      data.items.unshift(main)
    }
    return data
  },
  ({ data }) => {
    const main = data.items.find((item) => item.isMain)
    if (main) {
      main.price = main.price * 2
      main.names.push('main')
    }
    return data
  },
  ({ data }) => {
    const item = data.items.at(-1)
    data.lastName = item?.name
    data.hasNames = Boolean(item?.names?.length)
    return data
  },
  ({ data }) => {
    let count = 0
    const add = (by = 1) => {
      count += by
      return count
    }
    add()
    data.first = add(2)
    data.second = add()
    return data
  },
  ({ data }) => {
    const rename = (item) => {
      item.name = `${item.name}!`
    }
    data.items.forEach(rename)
    return data
  },
  ({ data }) => {
    const touch = (list) => {
      for (const item of list) item.touched = true
    }
    touch(data.items)
    return data
  },
  ({ data }) => {
    const total = (items, key) => items.reduce((sum, item) => sum + (Number(item[key]) || 0), 0)
    data.prices = total(data.items, 'price')
    data.amounts = total(data.items, 'quantity')
    return data
  },
  ({ data }) => {
    let result
    if (data.tags.length) {
      result = data.tags[0]
    }
    data.result = result
    data.isMissing = result === undefined
    return data
  },
  ({ data }) => {
    const seo = { ...(data.seo || {}), title: data.name }
    if (seo.title.length > 3) seo.short = seo.title.slice(0, 3)
    data.seo = seo
    return data
  },
  ({ data }) => {
    const lines = data.lines ?? []
    let done = 0
    for (const line of lines) {
      if (line.checked === false) continue
      if (done >= 1) break
      done++
    }
    data.done = done
    return data
  },
  ({ data }) => {
    const matrix = data.items.map((item) => (item.names || []).map((name) => name.length))
    data.flat = matrix.flat()
    data.sum = matrix.flat().reduce((a, b) => a + b, 0)
    return data
  },
  ({ data }) => {
    const format = (value) => new Date(value).toISOString().split('T')[0]
    data.day = format(data.start)
    return data
  },
  ({ data }) => {
    const words = data.name.split('').filter((letter) => /[a-z]/i.test(letter))
    data.letters = words.length
    data.minutes = Math.max(1, Math.ceil(words.length / 200))
    return data
  },
  ({ data }) => {
    data.items.sort((a, b) => (a.price > b.price ? 1 : a.price < b.price ? -1 : 0))
    return data
  },
  ({ data }) => {
    data.items = [...data.items].sort((a, b) => b.price - a.price).slice(0, 2)
    return data
  },
  ({ data }) => {
    const status = data.items.length > 1 ? (data.tags.length ? 'full' : 'half') : 'empty'
    data.status = status
    return data
  },
  ({ data }) => {
    data.tags = data.tags
      .map((tag) => tag.trim().toLowerCase())
      .filter((tag, index, all) => tag && all.indexOf(tag) === index)
    return data
  },
  ({ data }) => {
    if (!data.items?.length) return data
    const [first] = data.items
    const { name, ...others } = first
    data.name = name
    data.others = others
    return data
  },
  ({ data }) => {
    const values = { a: 1, b: null, d: '' }
    data.values = values
    data.keys = Object.keys(values).length
    data.present = Object.values(values).filter((value) => value != null).length
    return data
  },
  ({ data }) => {
    const text = JSON.stringify({ name: data.name, tags: data.tags })
    data.text = text
    data.copy = JSON.parse(text).tags
    return data
  },
  ({ data }) => {
    const now = data.vat ?? 1
    let rate = now
    rate *= 100
    rate -= 1
    rate /= 2
    data.rate = rate.toFixed(1)
    return data
  },
  ({ data }) => {
    data.items.forEach((item, index) => {
      item.order = index
      item.names?.forEach((name) => {
        if (name.length > 2) {
          item.long = name
        }
      })
    })
    return data
  },
  ({ data }) => {
    const errors = []
    if (!data.name) errors.push('name')
    if (data.items.some((item) => item.price < 0)) errors.push('price')
    data.errors = errors
    data.valid = errors.length === 0
    return data
  },
  ({ data }) => {
    let index = 0
    const letters = []
    do {
      letters.push(data.name[index])
      index += 1
    } while (index < 3)
    data.letters = letters
    return data
  },
  ({ data }) => {
    const target = data.items[0]
    const others = data.items.filter((item) => item !== target)
    data.others = others.length
    return data
  },
  ({ data }) => {
    data.items = data.items.concat({ id: 99 }).reverse()
    return data
  },
  ({ data }) => {
    const lookup = { b: 'Bee', a: 'Ay' }
    data.items = data.items.map((item) => ({ ...item, label: lookup[item.name] ?? 'None' }))
    return data
  },
  ({ data }) => {
    const counter = (start) => {
      let value = start
      value += 1
      return { value }
    }
    data.one = counter(1).value
    data.two = counter(data.vat || 0).value
    return data
  },
  ({ data }) => {
    try {
      if (!data.name) throw new Error('No name')
      data.ok = true
    } catch (error) {
      data.ok = false
      data.message = error.message
    }
    return data
  },
  ({ data }) => {
    data.items.forEach((item) => {
      try {
        if (item.price > 5) return
        item.json = JSON.parse(item.name)
      } catch (error) {
        item.json = null
      }
    })
    return data
  },
  ({ data }) => {
    const pick = (object, ...keys) => keys.map((key) => object[key])
    data.picked = pick(data, 'name', 'vat')
    return data
  },
  ({ data }) => {
    const isEqual = JSON.stringify(data.items[0]) === JSON.stringify(data.items[1])
    data.isEqual = isEqual
    return data
  },
  ({ data }) => {
    var total = 0
    for (var i = 0; i < data.items.length; i++) total += data.items[i].price
    data.total = total
    return data
  },
  ({ data }) => {
    const {
      items: [{ id: firstId, names: [firstName] = [] } = {}],
    } = data
    data.firstId = firstId
    data.firstName = firstName
    return data
  },
  ({ data }) => {
    data.label = data.vat ? `${(data.vat * 100).toFixed(2)}%` : '-'
    data.big =
      data.items.some(({ price }) => price >= 10) || data.tags.every((tag) => tag.length === 1)
    return data
  },
  ({ data }) => {
    const chunk = (list, size) => {
      const result = []
      for (let i = 0; i < list.length; i += size) result.push(list.slice(i, i + size))
      return result
    }
    data.chunks = chunk(data.tags, 2)
    return data
  },
  ({ data }) => {
    const range = (from, to) => Array.from({ length: to - from + 1 }, (_, i) => from + i)
    data.range = range(2, 5)
    return data
  },
  ({ data }) => {
    const parse = (value) => {
      const number = parseInt(value, 10)
      return Number.isNaN(number) ? null : number
    }
    data.numbers = data.tags.map(parse)
    return data
  },
  ({ data }) => {
    let found = null
    data.items.forEach((item) => {
      if (item.id === 1) found = item
    })
    data.found = found ? found.name : 'none'
    return data
  },
  ({ data }) => {
    const stack = []
    for (const tag of data.tags) {
      if (stack.length && stack[stack.length - 1] === tag) stack.pop()
      else stack.push(tag)
    }
    data.stack = stack
    return data
  },
  () => ({
    prices: [1.005, 2.345, -1.5, 0.1 + 0.2, 12345.6789].map((price) => rounded(price)),
    exact: rounded(2.55555, 3),
  }),
  ({ data }) => {
    const [first, second] = data.name.split(' ', 2)
    return { first, second, all: 'a b c'.split(' ', 2), one: 'a-b'.split('-', 1)[0] }
  },
  ({ data }) => ({
    names: uniqueBy(data.items, 'name').map((item) => item.id),
    count: uniqueBy(data.items, 'id').length,
  }),
]
