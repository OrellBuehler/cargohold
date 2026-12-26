import type { CollectionBeforeChangeHook } from 'payload'

const francs = new Intl.NumberFormat('de-CH', { style: 'currency', currency: 'CHF' })
const day = { day: 'numeric', month: 'long', year: 'numeric' } as const
const languages = ['de-CH', 'fr-CH', 'en-GB', 'ja', 'pt-BR']

const showDate = (date, language) =>
  new Intl.DateTimeFormat(language, { ...day, weekday: 'long', timeZone: 'UTC' }).format(new Date(date))

export const country: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.total = francs.format(data.items.reduce((sum, item) => sum + item.price, 0))
    data.prices = data.items.map((item) => francs.format(item.price * 1234.5))
    return data
  },
  ({ data }) => {
    data.prices = languages.map((language) =>
      (data.items[0].price * 1500).toLocaleString(language, { style: 'currency', currency: 'EUR' }),
    )
    return data
  },
  ({ data }) => {
    data.count = data.items[0].quantity.toLocaleString()
    data.name = data.name.toLocaleString('de')
    data.large = (data.items.length * 1234567.891).toLocaleString('de-DE')
    data.part = (data.items[0].price / 7).toLocaleString('fr', { style: 'percent', minimumFractionDigits: 1 })
    data.short = (data.items[0].price * 987.654).toLocaleString('en-US', { maximumSignificantDigits: 3 })
    return data
  },
  ({ data }) => {
    const isWhole = Number.isInteger(data.items[0].price)
    const format = new Intl.NumberFormat('en-US', {
      style: 'currency',
      currency: data.vat ? 'USD' : 'JPY',
      minimumFractionDigits: isWhole ? 0 : 2,
      maximumFractionDigits: 2,
    })
    data.label = `${format.format(data.items[0].price)} (${format.format(-5)})`
    return data
  },
  ({ data }) => {
    data.dates = languages.map((language) => showDate(data.start, language))
    return data
  },
  ({ data }) => {
    const start = new Date(data.start)
    data.day = start.toLocaleDateString('de-CH', { timeZone: 'Europe/Zurich' })
    data.time = start.toLocaleTimeString('en-US', { timeZone: 'America/New_York' })
    data.both = start.toLocaleString('en-GB', { timeZone: 'Asia/Kolkata' })
    data.usual = `${start.toLocaleDateString()} ${start.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}`
    return data
  },
  ({ data }) => {
    const start = new Date(data.start)
    data.long = start.toLocaleString('de', { dateStyle: 'full', timeStyle: 'short', timeZone: 'UTC' })
    data.short = start.toLocaleDateString('en-US', { dateStyle: 'medium', timeZone: 'UTC' })
    data.mixed = start.toLocaleDateString('en-US', { hour: 'numeric', minute: '2-digit', timeZone: 'UTC' })
    data.hour = Number(start.toLocaleString('en-US', { hour: 'numeric', hour12: false, timeZone: 'UTC' }))
    return data
  },
  ({ data }) => {
    data.months = data.items.map((_, index) =>
      new Date(2026, index * 5, 1).toLocaleString('it', { month: 'long' }).toUpperCase(),
    )
    data.weekday = new Date(data.name).toLocaleDateString('en-US', { weekday: 'short' })
    return data
  },
]
