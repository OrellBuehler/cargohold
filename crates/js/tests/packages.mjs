import { spawnSync } from 'node:child_process'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'

const [folder, count = '4', zone] = process.argv.slice(2)
if (!zone) {
  for (const TZ of ['Europe/Zurich', 'America/St_Johns']) {
    const args = [process.argv[1], folder, count, TZ]
    spawnSync(process.execPath, args, { env: { ...process.env, TZ }, stdio: ['ignore', 'inherit', 'ignore'] })
  }
  process.exit()
}

const require = createRequire(resolve(folder, 'package.json'))
const dates = require('date-fns')
const lodash = require('lodash')
const slugify = require('slugify')
const escapeHtml = require('escape-html')

let seed = 7
const random = (limit) => {
  seed = (seed * 48271) % 2147483647
  return seed % limit
}
const one = (list) => list[random(list.length)]
const times = (length, make) => Array.from({ length }, make)

const known = [
  '2024-02-29T12:34:56.789Z',
  '2025-03-30T00:30:00.000Z',
  '2025-03-30T01:00:00.000Z',
  '2025-10-26T00:30:00.000Z',
  '2025-10-26T01:15:00.000Z',
  '2025-12-31T23:30:00.000Z',
  '2026-01-01T00:00:00.000Z',
  '2026-01-31T22:59:59.999Z',
  '2026-02-28T23:00:00.000Z',
  '2020-12-31T11:00:00.000Z',
  '1969-12-31T23:59:59.999Z',
].map(Date.parse)
const date = () => {
  const kind = random(20)
  if (kind === 0) return NaN
  if (kind < 8) return one(known)
  return Date.UTC(1995 + random(40), random(12), 1 + random(31), random(24), random(60), random(60), random(1000))
}
const near = (time) => time + (random(2) ? 1 : -1) * random([1e3, 6e4, 864e5, 3e9, 9e10][random(5)])
const amount = () => one([0, 1, -1, 2, 5, 7, -12, 13, 30, -45, 100, 365])
const pair = () => {
  const time = date()
  return [time, one([time, near(time), date()])]
}

const record = (name, args, run) => {
  let answer
  try {
    answer = run()
    if (answer instanceof Date) answer = answer.getTime()
    answer = answer === undefined ? {} : { answer }
  } catch (error) {
    answer = { error: `${error.name}: ${error.message}` }
  }
  console.log(JSON.stringify({ zone, name, args, ...answer }))
}
const each = (names, args, run = (name, args) => dates[name](...args)) => {
  for (const name of names) {
    for (let at = 0; at < Number(count); at++) {
      const own = args()
      record(name, own, () => run(name, own))
    }
  }
}

const steps = ['Milliseconds', 'Seconds', 'Minutes', 'Hours', 'Days', 'BusinessDays', 'Weeks', 'Months', 'Quarters', 'Years']
each(steps.flatMap((step) => [`add${step}`, `sub${step}`]), () => [date(), amount()])
each(['add', 'sub'], () => [
  date(),
  Object.fromEntries(['years', 'months', 'weeks', 'days', 'hours', 'minutes', 'seconds'].map((name) => [name, random(2) * amount()])),
])
const differences = ['Milliseconds', 'Seconds', 'Minutes', 'Hours', 'CalendarDays', 'Days', 'Weeks', 'CalendarMonths', 'Months', 'CalendarYears', 'Years']
each(differences.map((unit) => `differenceIn${unit}`), pair)
each(['compareAsc', 'compareDesc', 'isSameDay', 'isSameMonth', 'isSameYear'], pair)
const units = ['Minute', 'Hour', 'Day', 'Month', 'Quarter', 'Year']
each(units.flatMap((unit) => [`startOf${unit}`, `endOf${unit}`]), () => [date()])
each(['startOfWeek', 'endOfWeek'], () => [date(), random(7)], (name, [time, weekStartsOn]) => dates[name](time, { weekStartsOn }))
each(['isWeekend', 'getISOWeek', 'getWeek', 'getQuarter', 'getDayOfYear', 'getDaysInMonth', 'getUnixTime', 'formatISO'], () => [date()])
each(['fromUnixTime'], () => [random(2e9)])
each(['isWithinInterval'], () => [date(), date(), date()], (name, [time, start, end]) => dates[name](time, { start, end }))
each(['max', 'min'], () => times(3, date), (name, list) => dates[name](list))
each(['setMonth'], () => [date(), random(14) - 1])

const patterns = [
  'yyyy-MM-dd', 'dd.MM.yyyy HH:mm', 'PPP', 'PPPP', 'PP', 'P', 'p', 'pp', 'ppp', 'pppp', 'Pp', 'PPpp', 'PPPppp', 'PPPPpppp',
  "MMMM do, yyyy 'at' h:mm a", 'EEE, MMM d', 'EEEE', 'EEEEE', 'EEEEEE', 'eeee', 'ee', 'co', 'i', 'iiii', "yyyy-MM-dd'T'HH:mm:ss.SSSxxx",
  'QQQ yyyy', 'QQQQ', 'qo', 'wo', 'ww', "I 'of' R", 'RRRR', 'GGGG yyy', 'G', 'GGGGG', 'yy', 'yo', 'uuuu', 'MMMMM', 'LLL', 'Mo', 'LL',
  'bbbb', 'bbbbb', 'B', 'aaa', 'aaaa', 'aaaaa', 'hh:mm:ss b', 'KK', 'kk', 'ho', 'S', 'SS', 'SSSS', 'X', 'XX', 'XXX', 'x', 'xxxx', 'O', 'OOOO', 'z', 'zzzz', 't', 'T',
  "''yyyy''", "'it''s' EEEE", "'open", 'YYYY-MM-DD', 'DD', 'YYY', 'Do', 'n', 'yyyy年M月', "h 'o''clock'", 'dd/MM/yyyy, HH_mm',
]
for (const pattern of patterns) {
  each(['format'], () => [date(), pattern])
}
const locales = require('date-fns/locale')
for (const name of Object.keys(locales).sort()) {
  each(['formatIn'], () => [date(), one(patterns), name], (_, [time, pattern, name]) => dates.format(time, pattern, { locale: locales[name] }))
}
const texts = [
  '2026-01-31', '2026-01', '2026', '20260131', '2026-02-30', '2026-1-3', '2026-W05', '2026-W05-3', '2026W053', '2026-045', '2025-366', '2024-366',
  '2026-01-31T10', '2026-01-31T10:20', '2026-01-31T10:20:30', '2026-01-31T10:20:30.5', '2026-01-31T10:20:30.123Z', '2026-01-31T10:20:30+02:00',
  '2026-01-31T10:20:30-0330', '2026-01-31T10:20+05', '2026-01-31T24:00', '2026-01-31T24:01', '2026-01-31T25:00', '2026-01-31 10:20', '2026-01-31T1020',
  '2026-01-31T10:20:30+02:99', '2026-01-31T10,5', '10:20', 'T10:20', '', 'today', '+002026-01-31', '-000001-01-01', '20', '2026-13-01', '2026-01-31Z', '2026-03-29T02:30:00', '2026-10-25T02:30:00',
  '2026-01-31T10:20:30Z ', ' 2026-01-31', '2026-01-31T', '2026-W54', '2026-W01-8', '2026/01/31', '2026-01-31T10:20:60', '2026-01-31T10:20:30.123456Z',
]
for (const text of texts) {
  record('parseISO', [text], () => dates.parseISO(text))
}

if (zone === 'Europe/Zurich') {
  const words = [
    'Hello World', 'fooBar', 'foo_bar-baz', 'XMLHttpRequest', 'version 2.0', '1st place', '3RD Floor', 'Ärger im Büro', "don't stop", 'it’s', 'ÉCOLE élémentaire',
    'a1b2c3', '__init__', '  spaced  out ', '日本語 text', '👋🏽 hi there', '👨‍👩‍👧family', '🇨🇭🇩🇪', 'e\u0301tude', 'ß', 'ßoo', 'Œuvre', 'ŉ', '', 'ABCDef', 'aB', 'I ♥ you & me', '100%', '$5 < 6 | 7 > 3',
    'one\ntwo\tthree', 'a-b_c.d', 'İstanbul', 'ΑΣ', 'Straße 12b', 'foo--bar', "tom & jerry's", '1ST 2nd 13th 21st', '<b class="x">it\'s</b>', 'São Paulo', 'Đà Nẵng', 'Київ Щастя', 'Größe: 5€', 'x@y.com!', '✂️ cut', '𐐨abc',
  ]
  const parts = [...words.join(' ').split(''), 'A', 'B', 'z', '1', '2', ' ', ' ', '-', '_', '👍', '\u0308', '\u200d']
  const text = () => (random(3) ? one(words) : times(random(9), () => one(parts)).join('').toWellFormed())
  const cases = ['camelCase', 'capitalize', 'deburr', 'kebabCase', 'lowerFirst', 'snakeCase', 'startCase', 'upperFirst', 'words']
  const run = (name, args) => lodash[name](...args)
  for (const name of cases) {
    for (const word of words) {
      record(name, [word], () => lodash[name](word))
    }
  }
  each(cases, () => [text()], run)
  each(['truncate', 'truncate', 'truncate'], () => [text(), random(8), one(['...', '…', ''])], (name, [own, length, omission]) => lodash[name](own, { length, omission }))
  const leaf = () => one([null, 0, 1, 2.5, 10, '', 'a', 'b', 'B', '10', true, false, [], {}, { a: 1 }, [1, { b: 'x' }]])
  const item = () => ({ ...(random(4) ? { a: leaf() } : {}), ...(random(3) ? { b: { c: leaf() } } : {}), n: random(5) })
  const list = () => one([null, times(random(7), item)])
  const nested = { 'a.b': 1, a: { b: [{ c: 2 }, { 'd e': { f: null } }], '': { x: 5 } }, '': { y: 6 }, 0: 'zero', t: 'text' }
  const paths = ['a', 'a.b', 'a.b[0].c', 'a.b.0.c', "a['b'][1]['d e'].f", 'a.b[1]["d e"].f.g', 'a..x', '.y', '', '0', '[0]', 't[1]', 'missing', 'missing.deep', ['a', 'b', 0, 'c'], ['a.b'], [], 'a.b[-1]', 'a[b][0].c', 0]
  for (const path of paths) {
    record('get', [nested, path], () => lodash.get(nested, path))
    record('get', [null, path], () => lodash.get(null, path))
  }
  each(['isEqual', 'isEqual', 'isEqual', 'isEqual'], () => one([[leaf(), leaf()], [{ a: 1, b: [2] }, { b: [2], a: one([1, 2]) }], [item(), item()]]), run)
  each(['isEmpty', 'isEmpty', 'isEmpty'], () => [leaf()], run)
  each(['pick'], () => [one([null, item(), { ...item(), z: 1 }]), one([['a'], ['b', 'n'], ['z', 'n', 'a']])], run)
  each(['compact', 'uniq'], () => [one([null, times(random(9), leaf)])], run)
  each(['chunk'], () => [one([null, times(random(9), leaf)]), one([0, 1, 2, 3, 2.5, -1])], run)
  each(['groupBy', 'keyBy', 'sumBy', 'uniqBy', 'sortBy', 'groupBy', 'keyBy', 'sumBy', 'uniqBy', 'sortBy'], () => [list(), one(['a', 'n', 'b.c', 'b'])], run)
  each(['orderBy', 'orderBy'], () => [list(), one([['n', 'a'], ['n'], ['a', 'n']]), one([['desc'], ['asc', 'desc'], ['desc', 'desc'], []])], run)

  const options = [
    {}, { lower: true }, { lower: true, strict: true }, { replacement: '_' }, { locale: 'de', lower: true }, { locale: 'vi' }, { locale: 'uk' }, { locale: 'xx' },
    { trim: false }, { replacement: ' ' }, { replacement: '', strict: true }, { replacement: 'and' },
  ]
  for (const word of words) {
    const own = one(options)
    record('slugify', [word, {}], () => slugify(word))
    record('slugify', [word, own], () => slugify(word, own))
  }
  each(['slugify', 'slugify', 'slugify', 'slugify'], () => [text(), one(options)], (_, args) => slugify(...args))
  for (const word of [undefined, null, 5]) {
    record('slugify', [word ?? null, {}], () => slugify(word))
  }
  for (const word of [...words, null, 5]) {
    record('escapeHtml', [word], () => escapeHtml(word))
  }
}
