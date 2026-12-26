import { expect, test } from 'bun:test'

import { generator } from './random.ts'
import { caseFor, normalize, readCase, richText } from './writes.ts'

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
  expect([...kinds].sort()).toEqual(['create', 'delete', 'duplicate', 'read', 'restore', 'update', 'update many'])
  expect(JSON.stringify(all)).toContain('"type":"heading"')
})

test('changes globals', () => {
  const site = { ...collections[0]!, isGlobal: true, slug: 'site' }
  const random = generator(3)
  const kinds = Array.from({ length: 50 }, () => caseFor(random, [site], ids, []).steps.map(({ kind }) => kind)).flat()
  expect([...new Set(kinds)].sort()).toEqual(['read', 'restore', 'update global'])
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
