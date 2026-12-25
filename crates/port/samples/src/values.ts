import type { CollectionBeforeChangeHook } from 'payload'

export const values: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.slug = data.name
      ?.toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/(^-|-$)/g, '')
    data.initials = data.name
      .split(' ')
      .map((part) => part[0])
      .join('')
      .toUpperCase()
    return data
  },
  ({ data }) => {
    data.total = data.items
      .reduce((sum, item) => sum + item.price * (item.quantity ?? 1), 0)
      .toFixed(2)
    data.rounded = Math.round(data.items[0].price * 100) / 100
    data.max = Math.max(...data.items.map((item) => item.price))
    data.min = Math.min(0, ...data.items.map((item) => item.price))
    return data
  },
  ({ data }) => {
    const {
      name,
      items: [first],
      vat = 0.5,
    } = data
    return { name, first, vat }
  },
  ({ data }) => {
    const labels = { b: 'Bee', a: 'Ay' }
    data.labels = data.items.map((item) => labels[item.name] ?? 'none')
    data.label = labels[data.items[0].name] || data.name
    return data
  },
  ({ data }) => {
    switch (data.items.length) {
      case 1:
        data.kind = 'single'
        break
      case 2:
      case 3:
        data.kind = 'few'
        break
      default:
        data.kind = 'many'
    }
    return data
  },
  ({ data }) => {
    data.words = data.name.split(/\s+/).filter((word) => word.length > 0).length
    data.short = data.name.length > 3 ? `${data.name.substring(0, 3)}...` : data.name
    data.starts = data.name.startsWith('O')
    data.at = data.name.indexOf('e')
    return data
  },
  ({ data }) => {
    data.sorted = [...data.items].sort((a, b) => a.price - b.price).map((item) => item.id)
    data.byName = [...data.items]
      .sort((a, b) => (a.name > b.name ? 1 : -1))
      .map((item) => item.name)
    return data
  },
  ({ data }) => {
    data.ids = data.items.map(({ id }) => id)
    data.objects = data.items.map(({ id, name: title, ...rest }) => ({ id, title, rest }))
    return data
  },
  ({ data }) => {
    data.isNumber = typeof data.vat === 'number'
    data.isText = data.items.map((item) => typeof item.id === 'string')
    data.isObject = data.items.every((item) => typeof item === 'object' && item !== null)
    data.isArray = Array.isArray(data.tags)
    data.kinds = data.items.map((item) => typeof item.names)
    return data
  },
  ({ data }) => {
    let text = ''
    for (let i = 0; i < data.items.length; i++) {
      text += `${i}:${data.items[i].name};`
    }
    data.text = text
    return data
  },
  ({ data }) => {
    let n = 0
    while (n < 5) {
      n += 2
      if (n === 4) break
    }
    data.n = n
    return data
  },
  ({ data }) => {
    data.sum = Number(data.items[0].price) + parseInt('12px', 10) + parseFloat('1.5')
    data.isNaN = Number.isNaN(Number(data.name))
    data.isInteger = Number.isInteger(data.items[0].price)
    data.fixed = Number((1.005 * 100).toFixed(1))
    return data
  },
  ({ data }) => {
    if (!data.lines) {
      data.lines = []
    }
    data.lines.push({ a: 3 })
    data.count = data.lines.length
    return data
  },
  ({ data }) => {
    data.meta = { ...(data.meta || {}), title: data.name, tags: data.tags?.join(', ') }
    data.meta.title = data.meta.title || 'none'
    return data
  },
  ({ data }) => {
    data.items = data.items.map((item) => (item.id === 1 ? { ...item, price: 0 } : item))
    data.rest = data.items.filter((item) => item.id !== 1).length
    return data
  },
  ({ data }) => {
    data.items = data.items.filter(Boolean).slice(0, 2)
    data.tags = data.tags.includes('a') ? data.tags : [...data.tags, 'a']
    return data
  },
  ({ data }) => {
    const found = data.items.find((item) => item.name === 'a')
    data.found = found
    data.price = found?.price ?? null
    data.quantity = found ? found.quantity : 0
    return data
  },
  ({ data }) => {
    const groups = data.items.reduce((all, item) => {
      const key = item.name
      if (!all[key]) all[key] = []
      all[key].push(item)
      return all
    }, {})
    data.groups = groups
    data.names = Object.keys(groups).sort()
    return data
  },
  ({ data }) => {
    const map = data.items.reduce((all, item) => ({ ...all, [item.id]: item.name }), {})
    return map
  },
  ({ data }) => {
    data.text = JSON.stringify({ name: data.name, vat: data.vat })
    data.parsed = JSON.parse(data.text).name
    data.pretty = JSON.stringify(data.items[0]).length
    return data
  },
  ({ data }) => {
    data.x = data.vat || 'none'
    data.y = data.vat ?? 'none'
    data.z = !data.vat
    data.w = !!data.name && data.items.length > 0
    return data
  },
  ({ data }) => {
    data.a = String(data.vat)
    data.b = `${data.missing}`
    data.c = '' + data.items[0].price
    data.d = data.items[0].id + '-' + data.name
    data.e = data.items[0].price + data.items[0].quantity
    return data
  },
  ({ data }) => {
    data.name = data.name.trim().replace(/ /g, '_').replace('x', 'y')
    data.padded = String(data.items[0].id).padStart(5, '0').padEnd(7, '-')
    data.repeated = 'ab'.repeat(2)
    data.char = data.name.charAt(0).toUpperCase() + data.name.slice(1)
    return data
  },
  ({ data }) => {
    data.none = null
    data.isNull = data.none === null
    data.isUndefined = data.missing === undefined
    data.isNullish = data.missing == null
    delete data.none
    return data
  },
  ({ data }) => {
    const keys = Object.keys(data)
    for (const key of keys) {
      if (typeof data[key] === 'string') {
        data[key] = data[key].trim()
      }
    }
    return data
  },
  ({ data }) => {
    for (const [key, value] of Object.entries(data)) {
      if (value === '' || value === null) {
        delete data[key]
      }
    }
    return data
  },
  ({ data }) => {
    const clean = Object.fromEntries(
      Object.entries(data).filter(([, value]) => typeof value !== 'object'),
    )
    return clean
  },
  ({ data }) => {
    const upper = Object.fromEntries(
      Object.entries(data.items[0]).map(([key, value]) => [key.toUpperCase(), value]),
    )
    return upper
  },
  ({ data }) => {
    for (const key in data.items[0]) {
      data[`item_${key}`] = data.items[0][key]
    }
    return data
  },
  ({ data }) => {
    const walk = (items) =>
      items.map((item) => ({
        name: item.name,
        names: (item.names || []).map((name) => name.toUpperCase()),
      }))
    data.walked = walk(data.items)
    return data
  },
  ({ data }) => {
    const depth = (n) => (n <= 0 ? 0 : 1 + depth(n - 1))
    data.depth = depth(3)
    return data
  },
  ({ data }) => {
    data.tags = Array.from(new Set(data.tags.map((tag) => tag.trim())))
    data.set = new Set(data.tags).size
    return data
  },
  ({ data }) => {
    data.range = Array.from({ length: 3 }, (_, index) => index * 2)
    data.filled = new Array(2).fill(0)
    data.keys = [...Array(3).keys()]
    return data
  },
  ({ data }) => {
    data.price =
      data.items[0].price > 2 && data.items[0].price <= 10
        ? 'mid'
        : data.items[0].price > 10
          ? 'high'
          : 'low'
    return data
  },
  ({ data }) => {
    const [a, b = 'none'] = data.name.split(' ')
    data.first = a
    data.last = b
    return data
  },
  ({ data }) => {
    data.match = data.start.match(/^(\d{4})-(\d{2})/)?.[1]
    data.test = /^\d+$/.test(data.name)
    const result = /(\d+)-(\d+)/.exec(data.start)
    data.month = result ? result[2] : null
    return data
  },
  ({ data }) => {
    data.replaced = data.name.replace(/[aeiou]/gi, (letter) => letter.toUpperCase())
    data.camel = 'some-text-here'.replace(/-([a-z])/g, (_, letter) => letter.toUpperCase())
    return data
  },
  ({ data }) => {
    data.nested = { a: { b: 0 } }
    data.nested.a.b = 7
    data.nested.a.c = [1, 2]
    data.nested.a.c.push(3)
    return data
  },
  ({ data }) => {
    const items = data.items
    items.push({ id: 9 })
    data.count = items.length
    return data
  },
  ({ data }) => {
    const item = data.items[0]
    item.price = 42
    item.changed = true
    return data
  },
  ({ data }) => {
    data.items[0].price = 5
    data.items[data.items.length - 1].last = true
    return data
  },
  ({ data }) => {
    const last = data.items.pop()
    data.last = last
    const first = data.items.shift()
    data.first = first
    return data
  },
  ({ data }) => {
    data.items.splice(0, 1)
    data.items.splice(1, 0, { id: 7 })
    return data
  },
  ({ data }) => {
    data.joined = data.items
      .map((item) => item.name)
      .concat(['z'])
      .join('/')
    data.index = data.items.map((item) => item.name).lastIndexOf('b')
    return data
  },
  ({ data }) => {
    data.total = 0
    data.items.forEach((item) => {
      if (!item.quantity) return
      data.total += item.price * item.quantity
    })
    return data
  },
  ({ data }) => {
    data.a = data.items.length ? data.items[0].name : undefined
    data.b = [1, 2, 3].includes(data.items[0].id)
    data.c = ['b', 'x'].includes(data.items[0].name)
    data.d = 'price' in data.items[0]
    data.e = data.items[0].hasOwnProperty('zzz')
    data.f = Object.hasOwn(data.items[0], 'id')
    return data
  },
  ({ data }) => {
    data.pow = 2 ** 3 + (7 % 3) - Math.abs(-2) + Math.trunc(2.7) + Math.sqrt(16)
    data.bits = (5 & 3) | 8
    data.neg = -data.items[0].price
    data.plus = +'12'
    return data
  },
  ({ data }) => {
    let status = 'draft'
    if (data.name) status = 'named'
    else if (data.tags.length) status = 'tagged'
    data.status = status
    return data
  },
  ({ data }) => {
    outer: for (const item of data.items) {
      for (const name of item.names || []) {
        if (name === 'zz') continue outer
        data.hit = name
      }
    }
    return data
  },
  ({ data }) => {
    do {
      data.vat = (data.vat || 0) + 1
    } while (data.vat < 3)
    return data
  },
  ({ data }) => {
    data.escaped = data.name.replace(/&/g, '&amp;').replace(/</g, '&lt;')
    data.url = `/${[data.name, data.items[0].name].map(encodeURIComponent).join('/')}`
    data.lower = data.name.toLocaleLowerCase()
    data.normalized = data.items[0].name.normalize('NFD').replace(/[\u0300-\u036f]/g, '')
    return data
  },
  ({ data }) => {
    const { items, ...rest } = data
    const { a, b } = { a: 1, b: rest.name }
    return { a, b, keys: Object.keys(rest).length }
  },
  ({ data }) => {
    try {
      data.json = JSON.parse(data.name)
    } catch {
      data.json = null
    } finally {
      data.done = true
    }
    return data
  },
  ({ data }) => {
    const isValid = (item) => {
      if (!item.price) return false
      return item.price > 0
    }
    data.valid = data.items.filter(isValid).length
    data.invalid = data.items.filter((item) => !isValid(item)).length
    return data
  },
  ({ data }) => {
    data.items = data.items.map((item) => {
      const total = item.price * (item.quantity || 0)
      if (total > 5) {
        return { ...item, total, big: true }
      }
      return { ...item, total }
    })
    return data
  },
  ({ data }) => {
    data.list = data.items.flatMap((item) => [item.id, item.name])
    data.chars = [...data.name].length
    data.upper = data.name.split('').reverse().join('')
    return data
  },
  ({ data }) => {
    data.average =
      data.items.length > 0
        ? data.items.reduce((sum, { price }) => sum + price, 0) / data.items.length
        : 0
    data.percent = `${Math.round((1 / 3) * 100)}%`
    return data
  },
  ({ data }) => {
    const seo = data.seo ?? {}
    seo.title ??= data.name
    seo.count ||= 3
    data.seo = seo
    return data
  },
  ({ data }) => {
    data.bool = Boolean(data.name)
    data.num = Number(data.missing)
    data.str = [1, 2].toString()
    data.cmp = '10' > '9'
    data.cmp2 = data.items[0].price > '1'
    return data
  },
]
