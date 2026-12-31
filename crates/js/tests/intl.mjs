import { readFileSync } from 'node:fs'

const count = Number(process.argv[2] ?? 6)
const { currencies, locales } = JSON.parse(readFileSync(new URL('../src/intl/locales.json', import.meta.url)))

let seed = 7
const random = () => {
  seed = (seed * 48271) % 2147483647
  return seed / 2147483647
}
const one = (list) => list[Math.floor(random() * list.length)]
const maybe = (options, key, values) => {
  const value = one([undefined, ...values])
  if (value !== undefined) {
    options[key] = value
  }
}

const numbers = [0, -0, 1, -1, 0.5, 1.005, 2.675, -0.001, 999, 1000, 1234.5, 9999.995, 12345.678, -1234567.891, 1e21, 1.5e-7, NaN, Infinity]
const amount = () => one([one(numbers), Math.round(random() * 1e6) / 100, random() * 10 ** Math.floor(random() * 12)])

const numberOptions = () => {
  const options = {}
  maybe(options, 'style', ['currency', 'currency', 'percent'])
  if (options.style === 'currency') {
    options.currency = one([...Object.keys(currencies), 'CHF', 'EUR', 'USD', 'GBP', 'JPY', 'CHF', 'EUR', 'USD'])
    maybe(options, 'currencyDisplay', ['code', 'narrowSymbol', undefined, undefined])
  }
  if (random() < 0.15) {
    options.maximumSignificantDigits = one([1, 2, 3, 6])
  } else if (random() < 0.4) {
    options.minimumFractionDigits = one([0, 1, 2])
    maybe(options, 'maximumFractionDigits', [2, 3, 4])
  } else {
    maybe(options, 'maximumFractionDigits', [0, 1, 2, 5, undefined, undefined])
  }
  maybe(options, 'useGrouping', [false, true, undefined, undefined])
  maybe(options, 'minimumIntegerDigits', [2, undefined, undefined, undefined])
  return options
}

const styles = ['full', 'long', 'medium', 'short']
const counts = ['numeric', '2-digit']
const dateOptions = () => {
  const options = { timeZone: one(['UTC', 'Europe/Zurich', 'America/New_York', 'Asia/Kolkata']) }
  if (random() < 0.3) {
    maybe(options, 'dateStyle', styles)
    maybe(options, 'timeStyle', ['medium', 'short'])
  } else {
    maybe(options, 'weekday', ['long', 'short'])
    maybe(options, 'year', counts)
    maybe(options, 'month', ['numeric', '2-digit', 'long', 'short', 'long', 'short'])
    maybe(options, 'day', counts)
    if (random() < 0.4) {
      options.hour = one(counts)
      maybe(options, 'minute', counts)
      if (options.minute) {
        maybe(options, 'second', counts)
      }
    }
  }
  const hasTime = options.hour || options.timeStyle
  if (hasTime) {
    maybe(options, 'hour12', [true, false, undefined, undefined])
  }
  return options
}

const show = (value) => (Number.isFinite(value) && !Object.is(value, -0) ? value : Object.is(value, -0) ? '-0' : String(value))
for (const [locale, { dates }] of Object.entries(locales)) {
  for (let at = 0; at < count; at++) {
    const value = amount()
    const options = numberOptions()
    const answer = new Intl.NumberFormat(locale, options).format(value)
    console.log(JSON.stringify(['number', locale, options, show(value), answer]))
    if (dates !== undefined) {
      const time = Math.floor(random() * 4e12) - 5e11
      const options = dateOptions()
      const format = new Intl.DateTimeFormat(locale, options)
      const kinds = format.formatToParts(time).map(({ type, value }) => `${value.length} ${type}${value.includes('\u202f') ? '!' : ''}`)
      console.log(JSON.stringify(['date', locale, options, time, format.format(time), kinds.join(', ')]))
    }
  }
}
