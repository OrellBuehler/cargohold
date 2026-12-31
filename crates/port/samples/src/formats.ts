import type { CollectionBeforeChangeHook } from 'payload'

const formats = new Map<string, Intl.DateTimeFormat>()

const formatFor = (timeZone: string) => {
  let format = formats.get(timeZone)
  if (!format) {
    format = new Intl.DateTimeFormat('en-CA', {
      timeZone,
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    })
    formats.set(timeZone, format)
  }
  return format
}

const partOf = (parts: Intl.DateTimeFormatPart[], type: string) =>
  parts.find((part) => part.type === type)?.value ?? ''

const monthIn = (value: string, timeZone = 'Europe/Paris') => {
  const parts = formatFor(timeZone).formatToParts(new Date(value))
  return `${partOf(parts, 'year')}-${partOf(parts, 'month')}`
}

const formatIn = (language: string) =>
  new Intl.DateTimeFormat(language, { timeZone: 'UTC', dateStyle: 'medium', timeStyle: 'short' })

const priceIn = (language: string) =>
  new Intl.NumberFormat(language, { style: 'currency', currency: 'EUR' })

const last = '2027-02-28T23:30:00.000Z'

export const shown: CollectionBeforeChangeHook[] = [
  () => ({ paris: monthIn(last), lima: monthIn(last, 'America/Lima') }),
  () => ({
    text: formatIn('fr').format(new Date(last)),
    parts: formatIn('en').formatToParts(new Date(last)),
    prices: ['de', 'en'].map((language) => priceIn(language).format(1234.5)),
  }),
  ({ data }) => {
    try {
      return { month: monthIn(data.name) }
    } catch (error) {
      return { name: (error as Error).name, message: (error as Error).message }
    }
  },
  ({ data }) => {
    try {
      return { month: monthIn(last, data.name) }
    } catch (error) {
      return { name: (error as Error).name, message: (error as Error).message }
    }
  },
  () => {
    const day = new Intl.DateTimeFormat('en-GB', { month: 'long', day: 'numeric', timeZone: 'UTC' })
    const types = day.formatToParts(new Date(last)).map((part) => part.type)
    return { types, days: ['2027-01-02', '2027-03-04'].map((own) => day.format(new Date(own))) }
  },
]
