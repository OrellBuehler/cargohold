import { expect, test } from 'bun:test'

import { type Collection, generator } from './random.ts'
import { caseFor, complete, hasBrokenTime, normalize, readCase, richText, sameNumbers } from './writes.ts'

const collections = [
  {
    fields: [
      { name: 'title', type: 'text' },
      { fields: [{ name: 'size', type: 'number' }], name: 'rows', type: 'array' },
      { name: 'content', type: 'richText' },
    ],
    slug: 'posts',
    versions: {},
  },
]

const ids = new Map([['posts', [1, 2]]])

const cases = (seed: number) =>
  Array.from({ length: 200 }, (_, index) => {
    const random = generator(seed + index)
    return caseFor({ ...random, richText: () => richText(random, ids) }, collections, ids, ['en', 'es'])
  })

test('repeats the writes of a seed', () => {
  expect(cases(7)).toEqual(cases(7))
  expect(cases(7)).not.toEqual(cases(1007))
})

test('starts with a create and uses every kind of write', () => {
  const all = cases(1)
  expect(all.every(({ steps }) => steps[0]!.kind === 'create')).toBe(true)
  const kinds = new Set(all.flatMap(({ steps }) => steps.map(({ kind }) => kind)))
  expect([...kinds].sort()).toEqual(
    ['access', 'create', 'delete', 'duplicate', 'read', 'restore', 'update', 'update many', 'validate'],
  )
  expect(JSON.stringify(all)).toContain('"type":"heading"')
})

test('logs in with the last password', () => {
  const users: Collection = { auth: {}, fields: [{ name: 'email', type: 'email' }, { name: 'hash', type: 'text' }], slug: 'users' }
  const random = generator(5)
  const cases = Array.from({ length: 200 }, () => caseFor(random, [users], ids, []))
  const steps = cases.flatMap(({ steps }) => steps)
  expect(new Set(steps.map(({ kind }) => kind))).toContain('login')
  expect(steps.filter(({ data }) => data?.hash).length).toBeLessThan(40)
  for (const { steps } of cases) {
    const accounts = steps.filter(({ data, kind }) => kind !== 'login' && data?.password)
    const [login] = steps.slice(steps.indexOf(accounts.at(-1)!)).filter(({ kind }) => kind === 'login')
    if (login?.data?.password && login.data.password !== 'wrong') {
      expect(accounts.at(-1)!.data).toHaveProperty('password', login.data.password)
    }
  }
})

test('names the claims of a token', () => {
  const claims = Buffer.from(JSON.stringify({ exp: 7300, iat: 100, id: 7 })).toString('base64url')
  const token = `eyJhbGciOiJIUzI1NiJ9.${claims}.x`
  expect(normalize({ token }, new Map([[7, 'this document']]))).toEqual({
    token: { exp: 7200, iat: 'now', id: 'this document' },
  })
})

test('follows ids that differ into relations', () => {
  const names: [Map<unknown, string>, Map<unknown, string>] = [new Map([[30, 'its copy']]), new Map([[29, 'its copy']])]
  expect(sameNumbers({ doc: 30, size: 30 }, { doc: 29, size: 7 }, names)).toEqual({ doc: 30, size: 7 })
})

test('changes globals', () => {
  const site = { ...collections[0]!, isGlobal: true, slug: 'site' }
  const random = generator(3)
  const kinds = Array.from({ length: 50 }, () => caseFor(random, [site], ids, []).steps.map(({ kind }) => kind)).flat()
  expect([...new Set(kinds)].sort()).toEqual(['access', 'read', 'restore', 'update global', 'validate'])
  expect(readCase(['update global site {}'], [collections[0]!, site]).collection).toBe(site)
})

test('reads a case as the report shows it', () => {
  const lines = [
    'create posts?draft=true&depth=1 with image.png as "a b.png" {"title":"x y"}',
    '    update many posts {"title":"with z.png"}',
    'delete posts',
  ]
  expect(readCase(lines, collections)).toEqual({
    collection: collections[0]!,
    steps: [
      { data: { title: 'x y' }, kind: 'create', query: ['draft=true', 'depth=1'], upload: { file: 'image.png', name: 'a b.png' } },
      { data: { title: 'with z.png' }, kind: 'update many', query: [] },
      { kind: 'delete', query: [] },
    ],
  })
  expect(() => readCase(['create nope {}'], collections)).toThrow('No collection nope')
})

test('compares documents without their own ids and times', () => {
  const body = (id: number, row: string) => ({
    doc: { id, count: id, createdAt: new Date().toISOString(), date: '2020-01-01T00:00:00.000Z', rows: [{ id: row, size: 1 }] },
  })
  const names = (id: number) => new Map<unknown, string>([[id, 'this document']])
  const one = normalize(body(7, '6a1f0c2b9d3e4f5a6b7c8d9e'), names(7))
  expect(one).toEqual({
    doc: { id: 'this document', count: 7, createdAt: 'now', date: '2020-01-01T00:00:00.000Z', rows: [{ id: 'new id 2', size: 1 }] },
  })
  expect(normalize(body(8, '6a1f0c2b9d3e4f5a6b7c8d9f'), names(8))).toEqual({
    doc: { ...(one as any).doc, count: 8 },
  })
})

test('names ids inside texts', () => {
  const names = new Map([['6b2fcf35345211318d57fae7', 'this document']])
  expect(normalize({ message: 'no "/users/6b2fcf35345211318d57fae7/copy"', slug: '6B2FCF35345211318D57FAE7' }, names)).toEqual({
    message: 'no "/users/this document/copy"',
    slug: 'this document in capitals',
  })
})

test('names a number only where it is the id of this collection', () => {
  const names = new Map([[4, 'this document']])
  const docs = [{ relationTo: 'pages', value: 4 }, { relationTo: 'posts', value: 4 }]
  expect(normalize({ list: { docs } }, names, 'posts')).toEqual({
    list: { docs: [{ relationTo: 'pages', value: 4 }, { relationTo: 'posts', value: 'this document' }] },
  })
  expect(normalize({ doc: { id: 4, user: { collection: 'users', id: 4 } } }, names, 'posts')).toEqual({
    doc: { id: 'this document', user: { collection: 'users', id: 4 } },
  })
  expect(normalize({ user: { collection: 'users', id: 4 } }, names, 'users')).toEqual({
    user: { collection: 'users', id: 'this document' },
  })
})

test('empties what a random reset leaves out', () => {
  expect(complete({ group: { a: 1 }, list: [2] }, { group: { a: null, b: null }, list: [], title: null })).toEqual({
    group: { a: 1, b: null },
    list: [2],
    title: null,
  })
})

test('finds times that are no dates', () => {
  const broken = ['create a {"createdAt":"\\"x"}', 'create a mutation { doc: createA(data: {updatedAt: 5}) { id } }']
  const fine = ['create a {"createdAt":"2020-01-01"}', 'create a mutation { doc: createA(data: {updatedAt: null}) { id updatedAt } }']
  expect([...broken, ...fine].map(hasBrokenTime)).toEqual([true, true, false, false])
})
