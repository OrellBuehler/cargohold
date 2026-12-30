import type { CollectionBeforeChangeHook } from 'payload'

const PREFIX = 'Tr🚚 '
const NAMES = ['b', 'a', 'x'] as const
const PRICES = { a: 2.5, b: 10, 'two words': 0 }
const LEVELS = [
  { name: 'low', from: 0, tags: [] as string[] },
  { name: 'mid', from: 3, tags: ['m'] },
  { name: 'high', from: 11, tags: ['h', 'hh'] },
]
const NESTED = { texts: { de: { hello: 'Hallo {name}' }, en: { hello: 'Hello {name}' } }, empty: '', zero: 0, none: null }
const PAIRS: [string, number][] = [['a', 1], ['b', 2]]
const DAY = 24 * 60 * 60 * 1000
const LIMIT = Number('12')
const FLAGS = { isOn: true, isOff: false }
const [FIRST, ...OTHERS] = NAMES
const { a: PRICE_A, ...PRICES_LEFT } = PRICES
const UPPER = NAMES.map((name) => name.toUpperCase())
const TOTAL = Object.values(PRICES).reduce((sum, price) => sum + price, 0)

const levelOf = (price: number) => [...LEVELS].reverse().find((level) => price >= level.from) ?? LEVELS[0]
const greet = (locale: string, name: string) => (NESTED.texts[locale as 'de'] ?? NESTED.texts.en).hello.replace('{name}', name)

export const known: CollectionBeforeChangeHook[] = [
  ({ data }) => ({
    upper: PREFIX.toUpperCase(),
    index: PREFIX.indexOf('🚚'),
    last: PREFIX.at(-1),
    part: PREFIX.substring(1, 4),
    trimmed: PREFIX.trim().length,
    split: PREFIX.split('r'),
    code: PREFIX.charCodeAt(2),
    point: PREFIX.codePointAt(2),
    has: PREFIX.includes('r'),
    repeated: PREFIX.repeat(2).length,
    joined: PREFIX + data.name + PREFIX.length,
    padded: 'x'.padStart(PREFIX.length, PREFIX),
    empty: NESTED.empty.length,
    isEmpty: !NESTED.empty,
    or: NESTED.empty || PREFIX,
    nullish: NESTED.empty ?? PREFIX,
    none: NESTED.none ?? 'none',
  }),
  ({ data }) => ({
    prices: data.items.map((item) => PRICES[item.name] ?? -1),
    known: data.items.filter((item) => item.name in PRICES).length,
    listed: data.items.map((item) => NAMES.indexOf(item.name)),
    isListed: data.items.every((item) => NAMES.includes(item.name)),
    spaced: PRICES['two words'],
    keys: Object.keys(PRICES),
    values: Object.values(PRICES),
    count: Object.keys(PRICES).length,
    entries: Object.entries(PRICES).filter(([, price]) => price > 0),
    most: Math.max(...Object.values(PRICES)),
    left: PRICES_LEFT,
    a: PRICE_A,
    total: TOTAL,
  }),
  ({ data }) => ({
    levels: data.items.map((item) => levelOf(item.price).name),
    tags: data.items.flatMap((item) => levelOf(item.price).tags),
    names: LEVELS.map((level) => level.name).join(),
    from: LEVELS.find((level) => level.name === data.tags[1]?.trim())?.from,
    second: LEVELS[1].tags[0],
    beyond: LEVELS[9]?.name,
    computed: LEVELS[data.items.length - 1]?.name,
    withTags: LEVELS.filter((level) => level.tags.length).length,
    sizes: LEVELS.map((level) => level.tags.length),
    all: LEVELS.flatMap((level) => level.tags),
  }),
  ({ data }) => ({
    german: greet('de', data.name),
    other: greet('fr', data.name),
    pairs: Object.fromEntries(PAIRS),
    pair: PAIRS.find(([name]) => name === data.items[0].name)?.[1],
    sum: PAIRS.reduce((sum, [, count]) => sum + count, data.items.length),
    first: FIRST,
    others: OTHERS,
    upper: UPPER,
    upperAt: UPPER[data.items.length % UPPER.length],
    sorted: [...NAMES].sort(),
    reversed: [...NAMES].reverse().join(''),
    slice: NAMES.slice(1),
    spread: { ...PRICES, b: data.items.length },
  }),
  ({ data }) => ({
    rules: [/^[a-z]$/.test(data.name), /ü/i.test(data.name)],
    found: `${data.name}a1b22`.match(/\d+/g),
    replaced: `${data.name}12`.replace(/\d/g, (digit) => String(Number(digit) * 2)),
    until: new Date(new Date(data.start).getTime() + 2 * DAY).toISOString(),
    days: (LIMIT * DAY) / DAY,
    isMore: data.items.length > LIMIT,
    limit: Math.min(LIMIT, data.items.length),
    on: FLAGS.isOn ? 'on' : 'off',
    off: FLAGS.isOff ? 'on' : 'off',
    flag: FLAGS.isOn && data.name,
    not: !FLAGS.isOff,
    text: `${FLAGS.isOn} ${NESTED.none} ${undefined} ${NESTED.zero} ${1.5} ${[1, [2, 3]]}`,
    sum: 1 + 2 + data.name,
    minus: '5' as unknown as number - 2,
    plus: '5' + 2,
    divided: 1 / 3,
    rest: -7 % 3,
    power: 2 ** 10,
    bits: (5 & 3) | 8,
    shifted: -1 >>> 28,
  }),
  ({ data }) => {
    let text = ''
    for (const letter of PREFIX) text = letter + text
    for (const { name, from } of LEVELS) text += `${name}${from}`
    for (const [name, count] of PAIRS) text += name.repeat(count)
    for (const key in PRICES) text += key.length
    for (let i = 0; i < NAMES.length; i++) text += NAMES[i] + i
    for (let i = PREFIX.length - 1; i >= 0; i -= 4) text += PREFIX[i]
    const own = [...NAMES, ...data.items.map((item) => item.name)]
    return { text, own, unique: [...new Set(own)].length, isLong: text.length > PREFIX.length * 2 }
  },
  ({ data }) => {
    const kind = data.items.length > 2 ? 'many' : data.items.length === 1 ? 'one' : 'some'
    switch (kind) {
      case 'many':
        return { kind, size: kind.length }
      case NAMES[0]:
        return { kind: 'never' }
      default: {
        const { length } = kind
        return { kind, length, first: kind[0], last: kind[kind.length - 1] }
      }
    }
  },
]
