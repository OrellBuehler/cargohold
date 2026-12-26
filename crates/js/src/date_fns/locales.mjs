import { createRequire } from 'node:module'
import fs from 'node:fs'
const require = createRequire(process.argv[2] + '/package.json')
const locales = require('date-fns/locale')
const widths = ['abbreviated', 'narrow', 'wide']
const ranges = { date: [1, 31], day: [1, 7], dayOfYear: [1, 366], hour: [0, 24], minute: [0, 59], month: [1, 12], quarter: [1, 4], second: [0, 59], week: [1, 53], year: [0, 99] }
const periods = ['am', 'pm', 'midnight', 'noon', 'morning', 'afternoon', 'evening', 'night']
const list = (count, start = 0) => Array.from({ length: count }, (_, at) => at + start)
const lines = []
for (const [name, locale] of Object.entries(locales).sort(([a], [b]) => (a < b ? -1 : 1))) {
  const { localize, formatLong, options = {} } = locale
  const named = (key, of, own) =>
    Object.fromEntries(own.flatMap((width) => ['formatting', 'standalone'].map((context) => [context, width])).map(([context, width]) => [`${context} ${width}`, of.map((value) => { try { return localize[key](value, { width, context }) ?? "" } catch { return "" } })]))
  const tidy = (table) => {
    for (const [key, value] of Object.entries(table)) {
      const [context, width] = key.split(' ')
      if (context === 'standalone' && JSON.stringify(value) === JSON.stringify(table[`formatting ${width}`])) delete table[key]
    }
    return Object.fromEntries(Object.entries(table).map(([key, value]) => [key.replace('formatting ', ''), value]))
  }
  const ordinals = {}
  const digits = String(localize.ordinalNumber(1234567890, { unit: 'year' })).match(/\p{Nd}/gu).join('')
  const own_digits = digits === '1234567890' ? undefined : [...digits.slice(-1), ...digits.slice(0, -1)].join('')
  const plain = (text) => own_digits ? String(text).replace(/\p{Nd}/gu, (d) => own_digits.indexOf(d)) : String(text)
  for (const [unit, [from, to]] of Object.entries(ranges)) {
    const by = {}
    for (let n = from; n <= to; n++) {
      const text = plain(localize.ordinalNumber(unit === 'year' ? 1900 + n : n, { unit }))
      const template = text.replace(String(unit === 'year' ? 1900 + n : n), '{}')
      ;(by[template] ??= []).push(n)
    }
    if (unit === 'year') for (let n = 1000; n < 3100; n++) {
      const text = plain(localize.ordinalNumber(n, { unit })), t = Object.keys(by).find((k) => by[k].includes(n % 100))
      if (t.replace('{}', n) !== text) { console.error(name, 'year', n, text, t); break }
    }
    const [[usual], ...others] = Object.entries(by).sort(([, a], [, b]) => b.length - a.length)
    const value = JSON.stringify([usual, Object.fromEntries(others)])
    ;(ordinals[value] ??= []).push(unit)
  }
  const own = {
    week: [options.weekStartsOn ?? 0, options.firstWeekContainsDate ?? 1],
    dates: ['short', 'medium', 'long', 'full'].map((width) => formatLong.date({ width })),
    times: ['short', 'medium', 'long', 'full'].map((width) => formatLong.time({ width })),
    both: ['short', 'medium', 'long', 'full'].map((width) => formatLong.dateTime({ width })),
    eras: tidy(named('era', [0, 1], widths)),
    quarters: tidy(named('quarter', list(4, 1), widths)),
    months: tidy(named('month', list(12), widths)),
    days: tidy(named('day', list(7), ['abbreviated', 'narrow', 'short', 'wide'])),
    periods: tidy(named('dayPeriod', periods, widths)),
    ordinals: Object.entries(ordinals).map(([value, units]) => [units, ...JSON.parse(value)]),
    ...(own_digits ? { digits: own_digits } : {}),
    ...(localize.preprocessor ? { isFrench: true } : {}),
  }
  lines.push(`${JSON.stringify(name)}:${JSON.stringify(own)}`)
}
fs.writeFileSync(process.argv[3], `{\n${lines.join(',\n')}\n}\n`)
console.log(lines.length)
