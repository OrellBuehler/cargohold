import type { CollectionBeforeChangeHook } from 'payload'

import others, * as greetings from './greetings'

const texts = {
  de: { subject: 'Willkommen', text: (name: string) => `Hallo ${name}!` },
  en: { subject: 'Welcome', text: (name: string) => `Hi ${name}!` },
  options: { color: 'red', sizes: [1, 2] },
}

const words = {
  a: { sizes: [1], subject: 'A', text: greetings.greet },
  b: { sizes: [], subject: 'Bee', text: (name: string) => name.repeat(2) },
  other: { subject: 'Other', text: () => '-' },
}

const prices = {
  currency: 'CHF',
  net(item) {
    return (item.price ?? 0) * (item.quantity ?? 1)
  },
  gross(item, vat: number) {
    const net = this.net(item)
    return Math.round(net * (1 + vat) * 100) / 100
  },
  format(value: number) {
    return `${this.currency} ${value.toFixed(2)}`
  },
}

const shapes: Record<string, (item) => unknown> = {
  a: (item) => item.price * 2,
  b: ({ name, quantity }) => {
    if (!quantity) return `no ${name}`
    return `${quantity} ${name}`
  },
  x: () => null,
}

const steps = {
  long: async (data) => {
    data.kind = 'long'
    await Promise.resolve()
    return { ...data, count: data.items.length }
  },
  short: async (data) => {
    data.kind = 'short'
    return data
  },
}

class Labels {
  static separator = ' / '

  static join(...parts: unknown[]) {
    return parts.filter(Boolean).join(Labels.separator)
  }

  static of(item) {
    return this.join(item.name, item.price)
  }
}

class Tax {
  rate = 0.081
  names: Record<string, string> = { a: 'reduced' }

  constructor(private readonly digits: number) {}

  get factor() {
    return 1 + this.rate
  }

  on(price: number) {
    return Number((price * this.rate).toFixed(this.digits))
  }

  nameFor(item) {
    return this.names[item.name] ?? 'normal'
  }
}

const tax = new Tax(2)

export const services: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const { subject, text } = data.name === 'x' ? texts.en : texts.de
    data.subject = subject
    data.text = text(data.name)
    data.other = texts.en.text('you')
    data.color = texts.options.color
    data.sizes = texts.options.sizes.length
    return data
  },
  ({ data }) => {
    const locale = data.name === 'x' ? 'en' : 'de'
    const { subject, text } = texts[locale]
    data.subject = subject
    data.text = text(data.name)
    data.short = texts[locale].text(data.name).slice(0, 4)
    return data
  },
  ({ data }) => {
    data.lines = data.items.map((item) => {
      const { subject, text } = words[item.name] ?? words.other
      return `${subject}: ${text(item.name)}`
    })
    const main = words[data.items[0].name] || words.other
    data.main = main.subject.length + (main.sizes?.length ?? 0)
    return data
  },
  ({ data }) => {
    data.items = data.items.map((item) => ({
      ...item,
      gross: prices.gross(item, data.vat ?? 0.077),
      label: prices.format(prices.net(item)),
    }))
    data.nets = data.items.map(prices.net)
    return data
  },
  ({ data }) => {
    data.shapes = data.items.map((item) => shapes[item.name]?.(item) ?? 'none')
    return data
  },
  async ({ data }) => {
    const kind = data.items.length > 2 ? 'long' : 'short'
    return await steps[kind](data)
  },
  ({ data }) => {
    data.labels = data.items.map((item) => Labels.of(item))
    data.joined = Labels.join('a', data.name, 'b')
    return data
  },
  ({ data }) => {
    data.taxes = data.items.map((item) => tax.on(item.price))
    data.names = data.items.map((item) => tax.nameFor(item))
    data.rate = tax.rate
    return data
  },
  async ({ data }) => {
    data.greeting = greetings.greet(data.name)
    data.initials = greetings.initials(data.name, '.')
    data.fallback = others.fallback(data.name)
    data.isMany = data.items.length >= greetings.LIMIT
    return greetings.later(data)
  },
]
