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

const failed = (error: any) => ({ issues: error.issues, message: error.message, name: error.name })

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
    data.results = [...texts, ...others].map((value) => plain.string.safeParse(value))
    data.numbers = [...texts, ...others].map((value) => plain.number.safeParse(value).success)
    data.booleans = others.map((value) => plain.boolean.safeParse(value))
    return data
  },
  ({ data }) => {
    data.dates = texts.map((value) => plain.date.safeParse(value))
    data.times = texts.map((value) => plain.time.safeParse(value))
    data.datetimes = texts.map((value) => plain.datetime.safeParse(value))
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
    data.results = texts.map((value) =>
      all.safeParse({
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
      }),
    )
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
    data.web = texts.map((value) => web.safeParse(value))
    data.files = texts.map((value) => file.safeParse(value))
    return data
  },
  ({ data }) => {
    data.above = others.map((value) => numbers.above.safeParse(value))
    data.even = others.map((value) => numbers.even.safeParse(value))
    data.int = others.map((value) => numbers.int.safeParse(value))
    data.negative = others.map((value) => numbers.negative.safeParse(value).success)
    data.within = others.map((value) => numbers.within.safeParse(value))
    return data
  },
  ({ data }) => {
    data.amounts = [...texts, ...others].map((value) => amount.safeParse(value))
    data.flags = [...texts, ...others].map((value) => z.coerce.boolean().parse(value))
    data.words = others.map((value) => z.coerce.string().safeParse(value))
    return data
  },
  ({ data }) => {
    const accounts = [
      { password: 'secret', confirm: 'secret' },
      { password: 'long secret', confirm: 'long secre' },
      { password: 'long secret', confirm: 'long secret', username: 'ada' },
      { password: 5, confirm: 5 },
    ]
    data.results = accounts.map((value) => signup.safeParse(value))
    return data
  },
  ({ data }) => {
    data.shapes = shapes.map((value) => shape.safeParse(value))
    data.either = others.map((value) => either.safeParse(value))
    return data
  },
  ({ data }) => {
    const values = [{ ab: 1, cd: 'x', ef: null }, { a: 1 }, { ab: true }, { ab: 0.25 }, 5, []]
    data.settings = values.map((value) => settings.safeParse(value))
    const lists = [[1, 2], [1], [1, 2, 'a', 'b'], [1, 2, 3], ['a'], {}]
    data.points = lists.map((value) => point.safeParse(value))
    return data
  },
  ({ data }) => {
    const values = [{ a: 1 }, { a: 1, b: 'x' }, { a: 1, b: 2, c: 3 }, { b: 'x' }]
    data.strict = values.map((value) => strict.safeParse(value))
    data.loose = values.map((value) => loose.safeParse(value))
    data.checked = values.map((value) => checked.safeParse(value))
    data.both = values.map((value) => both.safeParse(value))
    data.picked = values.map((value) => both.safeParse({ ...value, b: 'y' }).data)
    return data
  },
  ({ data }) => {
    data.events = events.map((value) => event.safeParse(value))
    data.ranges = events.map((value) => range.safeParse(value))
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
    const item = z.object({
      id: z.union([z.string(), z.number()]),
      name: z.string().transform((value) => value.trim().toUpperCase()),
      price: z.number().nonnegative().catch(0),
      quantity: z.number().default(1),
      slug: z.string().nullable().default(null),
    })
    const list = z.array(item).min(1, { message: 'Add an item' }).max(2)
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
      query.safeParse({ limit: '', name: data.name }),
      query.safeParse({ limit: '5', name: 'xy', page: '1' }),
      query.safeParse({ limit: 'a', page: '7', name: 'y' }),
    ]
    return data
  },
  async ({ data }) => {
    const update = contact.partial().omit({ terms: true }).extend({ note: z.string().readonly().optional() })
    const picked = contact.pick({ email: true, name: true }).required()
    const partial = await update.safeParseAsync({ name: data.name, note: 'n', tags: data.tags })
    data.partial = partial.success ? partial.data : z.prettifyError(partial.error)
    data.keys = contact.keyof().safeParse(data.name).success
    data.picked = picked.safeParse(data)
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
]
