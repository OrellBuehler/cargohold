import { writeFileSync } from 'node:fs'

const [to] = process.argv.slice(2)

const languages =
  'af am ar az be bg bn bs ca cs cy da de el en es et eu fa fi fil fo fr fy ga gl gsw gu he hi hr hu hy id is it ja ka kk km kn ko ky lb lo lt lv mk ml mn mr ms mt my nb ne nl nn no pa pl ps pt rm ro ru si sk sl sq sr sv sw ta te th tr uk ur uz vi zh zu'
const scripts =
  'az-Cyrl bs-Cyrl sr-Cyrl sr-Latn uz-Cyrl zh-Hans zh-Hans-CN zh-Hans-HK zh-Hans-SG zh-Hant zh-Hant-HK zh-Hant-TW'
const letters = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ']
const regions = letters.flatMap((first) => letters.map((second) => first + second))

const locales = languages.split(' ').flatMap((language) => {
  const own = regions.map((region) => `${language}-${region}`)
  return [language, ...own.filter((tag) => new Intl.NumberFormat(tag).resolvedOptions().locale === tag)]
})
locales.push(...scripts.split(' '))

const collection = () => {
  const places = new Map()
  const items = []
  return {
    items,
    place: (item) => {
      const key = JSON.stringify(item)
      if (!places.has(key)) {
        places.set(key, items.length)
        items.push(item)
      }
      return places.get(key)
    },
  }
}
const patterns = collection()
const names = collection()
const symbols = collection()
const lists = collection()
const blocks = collection()

const placed = (texts) => lists.place(texts.map(patterns.place))

const english = new Intl.DisplayNames('en', { type: 'currency' })
const currencies = Intl.supportedValuesOf('currency').filter((code) => !/\(\d|^X/.test(english.of(code) + code))
currencies.push('XAF', 'XCD', 'XOF', 'XPF')

const months = [...Array(12).keys()].map((month) => Date.UTC(2026, month, 15))
const weekdays = [...Array(7).keys()].map((day) => Date.UTC(2026, 0, 4 + day))
const hours = [...Array(24).keys()].map((hour) => Date.UTC(2026, 0, 5, hour, 7, 8))
const probe = hours[3]
const NAMED = { dayPeriod: ['a', hours], month: ['L', months], weekday: ['E', weekdays] }
const COUNTED = { day: 'd', hour: 'h', minute: 'm', month: 'M', second: 's', year: 'y' }
const LENGTHS = [undefined, 'long', 'short']
const COUNTS = [undefined, 'numeric', '2-digit']
const MONTHS = [undefined, 'numeric', '2-digit', 'long', 'short']
const CLOCKS = [[], ...['numeric', '2-digit'].flatMap((minute) => COUNTS.map((second) => [minute, second]))]
const STYLES = ['full', 'long', 'medium', 'short']

const dates = (locale) => {
  const own = { E: [], L: [], a: [] }
  const format = (options) => new Intl.DateTimeFormat(locale, { ...options, timeZone: 'UTC' })
  const { calendar } = format({}).resolvedOptions()
  if (!['buddhist', 'gregory'].includes(calendar)) {
    return undefined
  }
  const pattern = (options) => {
    const shown = format(options)
    const texts = shown.formatToParts(probe).map(({ type, value }) => {
      if (['era', 'literal'].includes(type)) {
        return value
      }
      if (/^\p{Nd}+$/u.test(value)) {
        return `{${COUNTED[type]}${[...value].length}}`
      }
      const [letter, times] = NAMED[type]
      const text = (time) => shown.formatToParts(time).find((part) => part.type === type)?.value.replaceAll('\u202f', ' ')
      const list = names.place(times.map(text))
      if (!own[letter].includes(list)) {
        own[letter].push(list)
      }
      return `{${letter}${own[letter].indexOf(list)}}`
    })
    return texts.join('').replaceAll('\u202f', ' ')
  }
  const between = (date, time) => {
    const parts = pattern({ ...date, ...time }).split(pattern(date))
    const [start, end] = parts.map((part) => part.replace(pattern(time), '{t}'))
    return parts.length === 2 ? patterns.place(`${start}{d}${end}`) : 0
  }

  const days = []
  for (const weekday of LENGTHS) {
    for (const year of COUNTS) {
      for (const month of MONTHS) {
        for (const day of COUNTS) {
          const isEmpty = !weekday && !year && !month && !day
          days.push(isEmpty ? '' : pattern({ day, month, weekday, year }))
        }
      }
    }
  }
  days.push(...STYLES.map((dateStyle) => pattern({ dateStyle })))

  const times = []
  for (const weekday of LENGTHS) {
    for (const hour of ['numeric', '2-digit']) {
      for (const [minute, second] of CLOCKS) {
        for (const hour12 of [undefined, true, false]) {
          times.push(pattern({ hour, hour12, minute, second, weekday }))
        }
      }
    }
  }
  for (const timeStyle of ['medium', 'short']) {
    for (const hour12 of [undefined, true, false]) {
      times.push(pattern({ hour12, timeStyle }))
    }
  }

  const time = { hour: 'numeric', minute: '2-digit' }
  const joins = [
    between({ day: 'numeric', month: 'long', weekday: 'long', year: 'numeric' }, time),
    between({ day: 'numeric', month: 'long', year: 'numeric' }, time),
    between({ day: 'numeric', month: 'short', year: 'numeric' }, time),
    between({ day: 'numeric', month: 'numeric', year: 'numeric' }, time),
  ]
  const styles = STYLES.flatMap((dateStyle) =>
    ['medium', 'short'].flatMap((timeStyle) =>
      [undefined, true, false].map((hour12) => pattern({ dateStyle, hour12, timeStyle })),
    ),
  )
  const cycles = [undefined, true, false].map((hour12) => {
    const parts = format({ hour: 'numeric', hour12 }).formatToParts(hours[0])
    const { value } = parts.find((part) => part.type === 'hour')
    const isHalf = hour12 ?? format({ hour: 'numeric' }).resolvedOptions().hour12
    const first = /^\p{Nd}{2}$/u.test(value) && isHalf ? 12 : 0
    return `${isHalf ? 12 : 24}-${first}`
  })
  return {
    cycles,
    dates: placed(days),
    joins,
    months: own.L,
    periods: own.a,
    styles: placed(styles),
    times: placed(times),
    weekdays: own.E,
    years: calendar === 'buddhist' ? 543 : undefined,
  }
}

const numbers = (locale) => {
  const parts = (value, options) => new Intl.NumberFormat(locale, options).formatToParts(value)
  const only = (list, type) => list.find((part) => part.type === type)?.value ?? ''
  const wrapped = (options) =>
    [1, -1].map((value) => {
      const texts = parts(value, { ...options, maximumFractionDigits: 0 }).map(({ type, value }) =>
        type === 'integer' ? '{n}' : type === 'currency' ? '{c}' : value,
      )
      return patterns.place(texts.join(''))
    })
  const style = (options) => {
    const wide = parts(1234567.5, { ...options, maximumFractionDigits: 1, minimumFractionDigits: 1 })
    const sizes = wide.filter((part) => part.type === 'integer').map((part) => [...part.value].length)
    const isShortGrouped = parts(options.style === 'percent' ? 12.34 : 1234, options).some((part) => part.type === 'group')
    return [
      ...wrapped(options),
      only(wide, 'decimal'),
      only(wide, 'group'),
      sizes.at(-1),
      sizes.length > 2 ? sizes.at(-2) : sizes.at(-1),
      isShortGrouped ? 1 : 2,
    ]
  }
  const price = (currency, currencyDisplay = 'code') => ({ currency, currencyDisplay, style: 'currency' })
  const marked = (list) => {
    const at = list.findIndex((part) => part.type === 'currency')
    const [before] = /[\u200e\u200f]*$/.exec(list[at - 1]?.value ?? '')
    const [after] = /^[\u200e\u200f]*/.exec(list[at + 1]?.value ?? '')
    return [before, list[at].value, after]
  }
  const [usualBefore, , usualAfter] = marked(parts(1, price('XXX')))
  const currency = (currency, currencyDisplay) => {
    const [before, value, after] = marked(parts(1, price(currency, currencyDisplay)))
    return `${before.replace(usualBefore, '')}${value}${after.replace(usualAfter, '')}`
  }
  const sign = ['GBP', 'JPY', 'USD', 'EUR'].find((code) => /^\p{S}$/u.test(currency(code, 'narrowSymbol')))
  const usual = style(price('XXX'))
  const known = (currencyDisplay) => {
    return Object.fromEntries(currencies.map((code) => [code, currency(code, currencyDisplay)]))
  }
  const digits = [...new Intl.NumberFormat(locale, { useGrouping: false }).format(9876543210)].reverse().join('')
  return {
    currency: usual,
    decimal: style({}),
    signs: wrapped(price(sign, 'narrowSymbol')),
    hasEnglishEuros: JSON.stringify(style(price('EUR'))) !== JSON.stringify(usual) || undefined,
    digits: digits === '0123456789' ? undefined : digits,
    narrow: known('narrowSymbol'),
    nan: parts(NaN)[0].value,
    percent: style({ style: 'percent' }),
    symbols: known('symbol'),
  }
}

const own = new Map(locales.map((locale) => [locale, { dates: dates(locale), ...numbers(locale) }]))

const usual = (kind) =>
  Object.fromEntries(
    currencies.map((code) => {
      const counts = {}
      for (const { [kind]: symbols } of own.values()) {
        counts[symbols[code]] = (counts[symbols[code]] ?? 0) + 1
      }
      return [code, Object.entries(counts).sort(([, one], [, two]) => two - one)[0][0]]
    }),
  )
const usualNarrow = usual('narrow')
const usualSymbols = usual('symbols')
const unusual = (list, others) =>
  symbols.place(Object.fromEntries(Object.entries(list).filter(([code, symbol]) => symbol !== others[code])))

const found = {}
for (const [locale, { dates, narrow, symbols, ...numbers }] of own) {
  const all = {
    dates: dates && blocks.place(dates),
    ...numbers,
    narrow: unusual(narrow, usualNarrow),
    symbols: unusual(symbols, usualSymbols),
  }
  const parent = found[locale.slice(0, locale.lastIndexOf('-'))] ?? found[locale.split('-')[0]]
  if (JSON.stringify(all) !== JSON.stringify(parent)) {
    found[locale] = all
  }
}
const digits = (currency) =>
  new Intl.NumberFormat('en', { currency, style: 'currency' }).resolvedOptions().maximumFractionDigits
const all = {
  currencies: Object.fromEntries(
    currencies.map((code) => [code, [usualSymbols[code], usualNarrow[code], digits(code)]]),
  ),
  names: names.items,
  patterns: patterns.items,
  lists: lists.items,
  symbols: symbols.items,
  dates: blocks.items,
  locales: found,
}
const lines = (value) =>
  Array.isArray(value)
    ? `[\n${value.map((item) => JSON.stringify(item)).join(',\n')}\n]`
    : `{\n${Object.entries(value).map(([key, item]) => `${JSON.stringify(key)}:${JSON.stringify(item)}`).join(',\n')}\n}`
const parts = Object.entries(all).map(([key, value]) => `${JSON.stringify(key)}:${lines(value)}`)
writeFileSync(to, `{${parts.join(',\n')}}\n`)
