import type { CollectionBeforeChangeHook } from 'payload'

import { APIError } from 'payload'
import * as zod from 'zod'
import { z, ZodError } from 'zod'

const texts = [
  'a@b.co',
  'Hello  World',
  ' trim me ',
  '',
  'x',
  '12',
  '2026-03-28',
  '2026-02-30',
  '2026-03-28T10:11:12.000Z',
  '2026-03-28T10:11:12+02:00',
  '10:11:12',
  'P3D',
  'https://example.com/path?x=1',
  'http://localhost:3000',
  'ftp://files.example.com',
  'mailto:a@b.co',
  '550e8400-e29b-41d4-a716-446655440000',
  '9f1c2f64-5717-4562-b3fc-2c963f66afa6',
  'cjld2cjxh0000qzrmn831i7rn',
  'tz4a98xxat96iws9zmbrgj3a',
  '01ARZ3NDEKTSV4RRFFQ69G5FAV',
  'V1StGXR8_Z5jdHi6B-myT',
  '192.168.0.1',
  '+41791234567',
  '🙂',
  'true',
  'zürich',
]
const others = [0, 1, -1, 2.5, 10, 100, 1e21, 0.3, true, false, null, [], [1], {}, { a: 1 }, ['a', 2, null]]

const contact = z.object({
  name: z.string().min(2, 'Name is too short').max(40),
  email: z.string().email({ message: 'Invalid email' }),
  age: z.number().int().positive().optional(),
  topic: z.enum(['sales', 'support']).default('support'),
  tags: z.array(z.string().trim().min(1)).max(3).optional(),
  address: z.object({ city: z.string(), zip: z.string().regex(/^\d{4}$/, 'Four digits') }).nullish(),
  terms: z.literal(true, { error: 'Accept the terms' }),
})

const contacts = [
  { name: 'Ada', email: 'ada@example.com', terms: true },
  { name: 'A', email: 'ada', terms: false, age: -2.5, topic: 'other', extra: 1 },
  { name: 'Ada', email: 'ada@example.com', terms: true, tags: [' a ', '', 'b', 'c'], address: { city: 'Bern', zip: '30' } },
  { name: 'Ada', email: 'ada@example.com', terms: true, tags: 'a', address: null, age: '3' },
  { name: 5, terms: 'yes', address: { zip: '3000' } },
  null,
  'text',
  [],
]

const plain = {
  boolean: z.boolean(),
  date: z.iso.date(),
  datetime: z.iso.datetime(),
  number: z.number(),
  offset: z.iso.datetime({ offset: true }),
  string: z.string(),
  time: z.iso.time(),
}

const signup = z
  .object({ password: z.string().min(8), confirm: z.string(), username: z.string().optional() })
  .refine((data) => data.password === data.confirm, {
    message: 'Passwords do not match',
    path: ['confirm'],
  })

const shape = z.discriminatedUnion('type', [
  z.object({ type: z.literal('circle'), radius: z.number() }),
  z.object({ type: z.literal('square'), side: z.number().min(1) }),
])

const shapes = [
  { type: 'circle', radius: 3 },
  { type: 'square', side: 0 },
  { type: 'square' },
  { type: 'line' },
  {},
  3,
]

const settings = z.record(z.string().min(2), z.union([z.string(), z.number().multipleOf(0.1), z.null()]))
const point = z.tuple([z.number(), z.number()]).rest(z.string())
const strict = z.strictObject({ a: z.number() })
const loose = z.looseObject({ a: z.number() })
const checked = z.object({ a: z.number() }).catchall(z.string())
const both = z.intersection(z.object({ a: z.number() }), z.object({ b: z.string() }))
const either = z.string().or(z.number()).or(z.array(z.boolean()))
const amount = z.coerce.number().min(0).max(100)
const event = z.object({
  title: z.string(),
  start: z.coerce.date(),
  end: z.coerce.date().optional(),
  created: z
    .string()
    .transform((value) => new Date(value))
    .optional(),
})
const range = event.refine((value) => !value.end || value.end > value.start, 'Ends before it starts')

const events = [
  { title: 'a', start: '2026-03-28', end: '2026-03-29T10:00:00Z' },
  { title: 'b', start: '2026-03-28', end: '2026-03-27' },
  { title: 'c', start: 'never' },
  { title: 'd', start: 0, created: '2025-01-01' },
  { title: 'e' },
]

const numbers = {
  above: z.number().gt(1).lt(10),
  even: z.number().multipleOf(2),
  int: z.int(),
  negative: z.number().negative(),
  within: z.number().min(0.3, 'too small').max(2.5, { error: 'too large' }),
}

const passwords = z
  .object({ confirm: z.string(), password: z.string().min(8) })
  .superRefine((value, ctx) => {
    if (value.confirm !== value.password) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        message: 'Passwords do not match',
        path: ['confirm'],
      })
    }
    if (/^(.)\1+$/.test(value.password)) {
      ctx.addIssue('Only one letter')
    }
  })
  .refine((value) => value.password !== 'secret-1', 'Too well known')

const parsed = z.string().transform((value, ctx) => {
  const number = Number.parseInt(value, 10)
  if (Number.isNaN(number)) {
    ctx.addIssue({ code: 'custom', message: `${value} is not a number` })
    return z.NEVER
  }
  return number
})

const pushed = z.coerce
  .string()
  .check((ctx) => {
    if (ctx.value.length > 2) {
      ctx.issues.push({ code: 'too_big', input: ctx.value, maximum: 2, origin: 'string' })
    }
  })
  .check((ctx) => {
    if (ctx.value.startsWith('a')) {
      ctx.issues.push({ code: 'custom', input: ctx.value, message: 'Starts with a' })
    }
  })

const split = z.preprocess((value, ctx) => {
  if (typeof value !== 'string') {
    ctx.addIssue({ code: 'custom', message: 'Not a text' })
    return value
  }
  return value.split(',').map((part) => part.trim())
}, z.array(z.string().min(1)))

type Category = { children?: Category[]; name: string }

const category: z.ZodType<Category> = z.object({
  children: z.lazy(() => category.array()).optional(),
  name: z.string(),
})

const menu = z.object({
  label: z.string().min(1),
  get items() {
    return z.array(menu).optional()
  },
})

const json: z.ZodType<unknown> = z.lazy(() =>
  z.union([z.string(), z.number(), z.boolean(), z.null(), z.array(json), z.record(z.string(), json)]),
)
const file = z.object({ category, values: json })

const cart = z
  .object({ items: z.array(z.object({ id: z.string(), price: z.number() })), limit: z.number() })
  .superRefine(({ items, limit }, ctx) => {
    const seen = new Set<string>()
    items.forEach((item, index) => {
      if (seen.has(item.id)) {
        ctx.addIssue({ code: 'custom', fatal: true, message: 'Twice', path: ['items', index, 'id'] })
      }
      seen.add(item.id)
    })
    const total = items.reduce((sum, item) => sum + item.price, 0)
    if (total > limit) {
      ctx.addIssue({ code: 'too_big', inclusive: true, maximum: limit, origin: 'number' })
    }
  })
  .refine((value) => value.items.length > 0, 'Empty')

enum Level {
  Low = 1,
  High = 'high',
}

const profile = z
  .object({
    birthday: z.coerce.date().min(new Date('1900-01-01'), 'Too old').max(new Date('2020-01-01')),
    code: z.string({ error: 'Code is needed' }).trim().toLowerCase().length(4),
    email: z.email().or(z.literal('')),
    level: z.enum(Level),
    links: z.array(z.union([z.url(), z.object({ label: z.string(), url: z.url() })])).nonempty(),
    nested: z.object({ list: z.array(z.object({ on: z.boolean() })) }).prefault({ list: [{ on: true }] }),
    nickname: z.string().nonempty({ message: 'Empty', abort: true }).regex(/^[a-z]+$/).optional(),
    size: z.literal(['s', 'm', 1, null]),
  })
  .transform(({ code, email, ...rest }) => ({ ...rest, contact: email || 'none', id: `#${code}` }))

const profiles = [
  {
    birthday: '1990-05-06',
    code: ' ABCD ',
    email: '',
    level: 1,
    links: ['https://a.example', { label: 'b', url: 'https://b.example' }],
    nickname: 'ada',
    size: null,
  },
  {
    birthday: '1890-05-06',
    code: 'abcde',
    email: 'nobody',
    level: 'low',
    links: [],
    nested: { list: [{ on: 'yes' }, { on: true }, 3] },
    nickname: '',
    size: 2,
  },
  { birthday: '2021-01-01T00:00:00Z', email: 'a@b.co', level: 'high', links: ['a', { label: 'c' }, 4], nickname: 'A1' },
  { birthday: null, code: null, links: null, nested: null, size: 's' },
]

const slot = z.discriminatedUnion(
  'kind',
  [
    z.object({ kind: z.enum(['day', 'week']), days: z.number().max(7) }),
    z.object({ kind: z.literal(['hour', 'minute']), length: z.number() }).strict(),
    z.discriminatedUnion('unit', [
      z.object({ kind: z.literal('other'), unit: z.literal('m') }),
      z.object({ kind: z.literal('other'), unit: z.literal('km'), far: z.boolean() }),
    ]),
  ],
  { error: 'Unknown slot' },
)

const slots = [
  { kind: 'week', days: 8 },
  { kind: 'minute', length: 5, more: 1 },
  { kind: 'other', unit: 'km' },
  { kind: 'other', unit: 'cm' },
  { kind: 'year' },
  'day',
]

const failed = (error: any) => ({ issues: error.issues, message: error.message, name: error.name })

const outcome = (result: any) =>
  result.success ? { data: result.data } : { issues: result.error.issues }

const check = (schema: any, value: unknown) => {
  const result = schema.safeParse(value)
  if (result.success) {
    return { ok: true, value: result.data }
  }
  return { errors: z.prettifyError(result.error), ok: false }
}

export const schemas: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.results = contacts.map((value) => {
      const result = contact.safeParse(value)
      if (!result.success) {
        return { error: result.error, flat: result.error.flatten(), message: result.error.message }
      }
      return result.data
    })
    return data
  },
  ({ data }) => {
    const { data: value, error, success } = contact.safeParse(data)
    if (!success) {
      throw new APIError(error.issues[0].message, 400, error.flatten().fieldErrors)
    }
    data.name = value.name
    return data
  },
  ({ data }) => {
    try {
      const { email, name } = contact.parse(data)
      data.label = `${name} <${email}>`
    } catch (error) {
      if (error instanceof ZodError) {
        data.errors = error.issues.map((issue) => `${issue.path.join('.')}: ${issue.message}`)
      } else {
        throw error
      }
    }
    return data
  },
  ({ data }) => {
    try {
      contact.parse(contacts[1])
    } catch (error) {
      if (error instanceof z.ZodError) {
        data.tree = z.treeifyError(error)
        data.pretty = z.prettifyError(error)
        data.flat = zod.flattenError(error)
        data.nested = error.format()
      }
    }
    return data
  },
  ({ data }) => {
    data.results = [...texts, ...others].map((value) => outcome(plain.string.safeParse(value)))
    data.numbers = [...texts, ...others].map((value) => plain.number.safeParse(value).success)
    data.booleans = others.map((value) => outcome(plain.boolean.safeParse(value)))
    return data
  },
  ({ data }) => {
    data.dates = texts.map((value) => outcome(plain.date.safeParse(value)))
    data.times = texts.map((value) => outcome(plain.time.safeParse(value)))
    data.datetimes = texts.map((value) => outcome(plain.datetime.safeParse(value)))
    data.offsets = texts.map((value) => plain.offset.safeParse(value).success)
    return data
  },
  ({ data }) => {
    const all = z.object({
      cuid: z.cuid().optional(),
      cuid2: z.cuid2().optional(),
      duration: z.iso.duration().optional(),
      e164: z.e164().optional(),
      email: z.email('no mail').optional(),
      emoji: z.emoji().optional(),
      guid: z.guid().optional(),
      ipv4: z.ipv4().optional(),
      nanoid: z.nanoid().optional(),
      ulid: z.ulid().optional(),
      url: z.url().optional(),
      uuid: z.uuid().optional(),
      uuidv4: z.uuidv4({ error: 'no id' }).optional(),
    })
    data.results = texts.map((value) => {
      const result = all.safeParse({
        cuid: value,
        cuid2: value,
        duration: value,
        e164: value,
        email: value,
        emoji: value,
        guid: value,
        ipv4: value,
        nanoid: value,
        ulid: value,
        url: value,
        uuid: value,
        uuidv4: value,
      })
      return outcome(result)
    })
    return data
  },
  ({ data }) => {
    const web = z.url({ hostname: /^example\.com$/, protocol: /^https?$/ })
    const file = z
      .string()
      .min(3)
      .startsWith('http', 'starts wrong')
      .endsWith('0')
      .includes('local')
      .toUpperCase()
    data.web = texts.map((value) => outcome(web.safeParse(value)))
    data.files = texts.map((value) => outcome(file.safeParse(value)))
    return data
  },
  ({ data }) => {
    data.above = others.map((value) => outcome(numbers.above.safeParse(value)))
    data.even = others.map((value) => outcome(numbers.even.safeParse(value)))
    data.int = others.map((value) => outcome(numbers.int.safeParse(value)))
    data.negative = others.map((value) => numbers.negative.safeParse(value).success)
    data.within = others.map((value) => check(numbers.within, value))
    return data
  },
  ({ data }) => {
    data.amounts = [...texts, ...others].map((value) => outcome(amount.safeParse(value)))
    data.flags = [...texts, ...others].map((value) => z.coerce.boolean().parse(value))
    data.words = others.map((value) => check(z.coerce.string(), value))
    return data
  },
  ({ data }) => {
    const accounts = [
      { password: 'secret', confirm: 'secret' },
      { password: 'long secret', confirm: 'long secre' },
      { password: 'long secret', confirm: 'long secret', username: 'ada' },
      { password: 5, confirm: 5 },
    ]
    data.results = accounts.map((value) => outcome(signup.safeParse(value)))
    return data
  },
  ({ data }) => {
    data.shapes = shapes.map((value) => outcome(shape.safeParse(value)))
    data.either = others.map((value) => outcome(either.safeParse(value)))
    return data
  },
  ({ data }) => {
    const values = [{ ab: 1, cd: 'x', ef: null }, { a: 1 }, { ab: true }, { ab: 0.25 }, 5, []]
    data.settings = values.map((value) => outcome(settings.safeParse(value)))
    const lists = [[1, 2], [1], [1, 2, 'a', 'b'], [1, 2, 3], ['a'], {}]
    data.points = lists.map((value) => outcome(point.safeParse(value)))
    return data
  },
  ({ data }) => {
    const values = [{ a: 1 }, { a: 1, b: 'x' }, { a: 1, b: 2, c: 3 }, { b: 'x' }]
    data.strict = values.map((value) => outcome(strict.safeParse(value)))
    data.loose = values.map((value) => outcome(loose.safeParse(value)))
    data.checked = values.map((value) => outcome(checked.safeParse(value)))
    data.both = values.map((value) => outcome(both.safeParse(value)))
    data.picked = values.map((value) => both.safeParse({ ...value, b: 'y' }).data)
    return data
  },
  ({ data }) => {
    data.events = events.map((value) => outcome(event.safeParse(value)))
    data.ranges = events.map((value) => outcome(range.safeParse(value)))
    return data
  },
  ({ data }) => {
    const result = event.safeParse({ title: data.name, start: data.start, end: data.end })
    if (result.success) {
      const { start, title } = result.data
      data.year = start.getUTCFullYear()
      data.title = title
      data.at = start.getTime()
      data.iso = start.toISOString()
      data.event = result.data
      data.hasEnd = Boolean(result.data.end)
    }
    return data
  },
  ({ data }) => {
    const list = z
      .array(
        z.object({
          id: z.union([z.string(), z.number()]),
          name: z.string().transform((value) => value.trim().toUpperCase()),
          price: z.number().nonnegative().catch(0),
          quantity: z.number().default(1),
          slug: z.string().nullable().default(null),
        }),
      )
      .min(1, { message: 'Add an item' })
      .max(2)
    const result = list.safeParse(data.items)
    data.items = result.success ? result.data : result.error.issues
    return data
  },
  ({ data }) => {
    const query = z.object({
      limit: z.preprocess((value) => (value === '' ? undefined : value), z.coerce.number().default(10)),
      name: z
        .string()
        .refine((value) => value.length > 1, { error: (issue) => `No name: ${issue.input}` })
        .refine((value) => !value.includes('x'), 'No x'),
      page: z.string().transform(Number).pipe(z.number().min(2)).optional(),
    })
    data.results = [
      outcome(query.safeParse({ limit: '', name: data.name })),
      outcome(query.safeParse({ limit: '5', name: 'xy', page: '1' })),
      check(query, { limit: 'a', page: '7', name: 'y' }),
    ]
    return data
  },
  async ({ data }) => {
    const update = contact.partial().omit({ terms: true }).extend({ note: z.string().readonly().optional() })
    const picked = contact.pick({ email: true, name: true }).required()
    const partial = await update.safeParseAsync({ name: data.name, note: 'n', tags: data.tags })
    data.partial = partial.success ? partial.data : z.prettifyError(partial.error)
    data.keys = contact.keyof().safeParse(data.name).success
    data.picked = check(picked, data)
    return data
  },
  ({ data }) => {
    const result = z.safeParse(z.nullable(z.array(z.string()).length(5)), data.tags)
    if (!result.success) {
      data.failed = failed(result.error)
      throw result.error
    }
    return data
  },
  ({ data }) => {
    const parsed = z.object({ name: z.string().min(1), vat: z.number().optional() }).parse(data)
    return { ...data, ...parsed, vat: parsed.vat ?? 1 }
  },
  ({ data }) => {
    data.profiles = profiles.map((value) => check(profile, value))
    return data
  },
  ({ data }) => {
    data.slots = slots.map((value) => outcome(slot.safeParse(value)))
    data.pretty = slots.map((value) => check(slot, value))
    return data
  },
  ({ data }) => {
    const rights = z.record(z.enum(['read', 'write']), z.boolean())
    const some = z.partialRecord(z.enum(['read', 'write']), z.boolean())
    const values = [{ read: true }, { read: true, write: false }, { read: 1, other: true }, {}, null]
    data.rights = values.map((value) => outcome(rights.safeParse(value)))
    data.some = values.map((value) => outcome(some.safeParse(value)))
    return data
  },
  ({ data }) => {
    const kinds = z.object({
      any: z.any(),
      caught: z.object({ a: z.number() }).catch({ a: 0 }),
      never: z.never().optional(),
      nothing: z.undefined(),
      nullable: z.number().nullable(),
      sure: z.string().optional().nonoptional('Say something'),
      unknown: z.unknown(),
    })
    data.kinds = [
      kinds.safeParse({ caught: 1, nullable: null, sure: 'a' }).data,
      z.treeifyError(kinds.safeParse({ caught: { a: 1 }, never: 1, nothing: 2, nullable: '1' }).error),
      outcome(kinds.safeParse({ any: 1, caught: { a: 1 }, nullable: 1, sure: undefined, unknown: [] })),
    ]
    return data
  },
  ({ data }) => {
    const trip = z
      .object({ from: z.string().min(1), stops: z.array(z.string()).max(2), to: z.string().min(1) })
      .refine((value) => value.from !== value.to, { error: 'Same place', path: ['to'] })
      .refine((value) => !value.stops.includes(value.to), { abort: true, error: 'Stops at the end' })
      .refine((value) => value.stops.length < 2, 'Too many')
      .transform((value) => [value.from, ...value.stops, value.to].join(' - '))
    const values = [
      { from: 'a', stops: ['b'], to: 'c' },
      { from: 'a', stops: ['a', 'b'], to: 'a' },
      { from: 'a', stops: ['b', 'c'], to: 'd' },
      { from: '', stops: ['b', 'c', 'd'], to: '' },
      { from: 'a', stops: 'b' },
    ]
    data.trips = values.map((value) => outcome(trip.safeParse(value)))
    data.trees = values.map((value) => {
      const { error } = trip.safeParse(value)
      return error ? z.treeifyError(error) : null
    })
    return data
  },
  ({ data }) => {
    const merged = z.intersection(
      z.object({ a: z.number(), b: z.object({ c: z.string() }) }),
      z.object({ a: z.number().min(2), b: z.object({ d: z.string().default('d') }) }),
    )
    const values = [{ a: 2, b: { c: 'c' } }, { a: 1, b: {} }, { b: { c: 'c', d: 1 } }]
    data.merged = values.map((value) => outcome(merged.safeParse(value)))
    return data
  },
  ({ data }) => {
    const values = [
      { confirm: 'secret-1', password: 'secret-1' },
      { confirm: 'secret-2', password: 'secret-1' },
      { confirm: '', password: 'short' },
      { password: 'aaaaaaaaaaaa', confirm: 'aaaaaaaaaaaa' },
      {},
    ]
    data.passwords = values.map((value) => outcome(passwords.safeParse(value)))
    data.pretty = values.map((value) => check(passwords, value))
    return data
  },
  ({ data }) => {
    const values = ['12', 'abc', '-3', '0x1f', 7, '']
    data.numbers = values.map((value) => outcome(parsed.safeParse(value)))
    data.pushed = values.map((value) => outcome(pushed.safeParse(value)))
    data.split = ['a, b', 'a,,b', '', 3, ['x']].map((value) => outcome(split.safeParse(value)))
    return data
  },
  ({ data }) => {
    const values = [
      { name: 'a' },
      { children: [{ name: 'b' }, { children: [{ name: 'c' }], name: 'd' }], name: 'a' },
      { children: [{ name: 'b' }, { children: [{ name: 3 }, {}] }], name: 'a' },
      { children: 'none', name: 'a' },
    ]
    data.trees = values.map((value) => outcome(category.safeParse(value)))
    data.menus = values.map(({ children, name }) =>
      outcome(menu.safeParse({ items: children, label: name })),
    )
    data.nested = [
      { items: [{ label: 'x', items: [{ label: 'y' }] }], label: 'm' },
      { items: [{ label: 'x', items: [{ label: '' }] }], label: 'm' },
    ].map((value) => outcome(menu.safeParse(value)))
    data.files = [
      { category: { name: 'a' }, values: { a: [1, { b: 'c' }] } },
      { category: { name: 'a', children: [{}] }, values: [[[]], { a: null }] },
    ].map((value) => outcome(file.safeParse(value)))
    return data
  },
  ({ data }) => {
    const query = z.object({
      page: z.coerce.number().optional().catch(undefined),
      sort: z.enum(['name', '-name']).catch('name'),
    })
    const values = [{}, { page: 'x', sort: 'y' }, { page: '3', sort: '-name' }, { page: null }]
    data.queries = values.map((value) => outcome(query.safeParse(value)))
    return data
  },
  ({ data }) => {
    const items = [
      [{ id: 'a', price: 3 }, { id: 'b', price: 4 }],
      [{ id: 'a', price: 3 }, { id: 'a', price: 4 }, { id: 'a', price: 5 }],
      [{ id: 'a', price: 300 }],
      [],
    ]
    data.carts = items.map((list) => outcome(cart.safeParse({ items: list, limit: 100 })))
    return data
  },
]
