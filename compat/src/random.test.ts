import { expect, test } from 'bun:test'

import { readRandomRules } from './lists.ts'
import { ask, compareAnswers, differences, findIds, generator, nameIds, purposeOf, readConfig, write } from './random.ts'

const collections = [
  {
    fields: [
      { name: 'title', type: 'text' },
      { fields: [{ name: 'size', type: 'number' }], name: 'shape', type: 'group' },
      { tabs: [{ fields: [{ name: 'seen', type: 'date' }], type: 'tab' }], type: 'tabs' },
    ],
    slug: 'posts',
  },
]

const requests = (seed: number) =>
  Array.from({ length: 200 }, (_, index) =>
    write(ask(generator(seed + index), collections, new Map([['posts', [1, 2]]]))),
  )

test('repeats the requests of a seed', () => {
  expect(requests(7)).toEqual(requests(7))
  expect(requests(7)).not.toEqual(requests(1007))
})

test('asks for every field', () => {
  const all = requests(1).join('\n')
  for (const name of ['title', 'shape.size', 'seen']) {
    expect(all).toContain(`[${name}][`)
  }
})

test('finds the fields of a block given by its name', () => {
  const field = { blocks: ['quote'], name: 'content', type: 'blocks' }
  const quote = { fields: [{ name: 'text', type: 'text' }, field], slug: 'quote' }
  const config = readConfig(JSON.stringify({ blocks: [quote], collections: [{ fields: [field], slug: 'pages' }] }))
  const { pairs } = Array.from({ length: 50 }, (_, index) => ask(generator(index), config.collections, new Map([['pages', [1]]])))
    .find(({ pairs }) => pairs.some(({ key }) => key.startsWith('where')))!
  expect(pairs.map(({ key }) => key).join()).toContain('content.text')
})

test('names every difference', () => {
  expect(differences({ docs: [{ id: 1 }] }, { docs: [{ id: 1 }] }, 'body')).toEqual([])
  expect(differences({ docs: [{ id: 1 }], page: 1 }, { docs: [{ id: 2 }], page: 2 }, 'body')).toEqual([
    'body.docs.0.id: Payload 1, Cargohold 2',
    'body.page: Payload 1, Cargohold 2',
  ])
  expect(differences({ a: null }, {}, 'body')).toEqual(['body.a: Payload null, Cargohold nothing'])
  expect(differences([1], [1, 2], 'body')).toEqual(['body: Payload 1 items, Cargohold 2 items'])
  expect(differences([1, 2, 1], [1, 2], 'body')).toEqual(['body: Payload 3 items, some twice, Cargohold 2 items'])
  expect(
    differences({ docs: [3, 3, 2], hasNextPage: true }, { docs: [3, 2, 1], hasNextPage: false }, 'body'),
  ).toEqual(['body.docs: Payload 3 items, some twice, Cargohold 2 items'])
  expect(
    differences({ docs: [3, 3, 1], hasNextPage: true }, { docs: [3, 2, 1], hasNextPage: false }, 'body'),
  ).toEqual(['body.docs.1: Payload 3, Cargohold 2', 'body.hasNextPage: Payload true, Cargohold false'])
  const same = { docs: [3, 3, 1], hasNextPage: true }
  expect(differences(same, structuredClone(same), 'body')).toEqual([])
})

test('ignores the order of invalid fields', () => {
  const answer = (...names: string[]) => ({
    body: {
      errors: [
        {
          data: { errors: names.map((path) => ({ message: 'Required', path })) },
          message: `The following fields are invalid: ${names.join(', ')}`,
          name: 'ValidationError',
        },
      ],
    },
    status: 400,
  })
  expect(compareAnswers(answer('a', 'b'), answer('b', 'a'))).toEqual([])
  expect(compareAnswers(answer('a', 'b'), answer('a', 'c'))).toHaveLength(2)
})

test('finds a difference that is on purpose', async () => {
  const { purposes } = await readRandomRules('postgres')
  const reason = (path: string, difference: string, ...shapes: string[]) =>
    purposeOf(purposes, { kind: '', pairs: shapes.map((shape) => ({ key: '', shape, value: '' })), path }, difference)?.reason
  const total = 'body.totalDocs: Payload 1, Cargohold 2'
  expect(reason('/posts?limit=x', 'body.limit: Payload "x", Cargohold 0')).toStartWith('A limit')
  expect(reason('/posts?limit=2', total)).toBeUndefined()
  expect(reason('/posts?where[a][equals]=1&where[a][like]=2', total)).toStartWith('All operators')
  expect(reason('/posts?where[a][in][0]=1&where[a][in][1]=2', total)).toBeUndefined()
  expect(reason('/posts?where[and][0][a][equals]=1&where[and][1][a][like]=2', total)).toBeUndefined()
  expect(reason('/posts?where[a][not_in]=1%2Cnull', total)).toStartWith('`not_in`')
  expect(reason('/posts?where[a][not_in]=1%2Cnull', 'status: Payload 200, Cargohold 500 ""')).toBeUndefined()
  expect(reason('/posts?sort=a%2Cid', total, 'sort text many')).toStartWith('Sorting')
  expect(reason('/posts?sort=a%2Cid', total, 'sort text')).toBeUndefined()
})

test('takes a condition that is given twice for one with an odd value', async () => {
  const { purposes } = await readRandomRules('mongodb')
  const pair = { key: 'where[a][equals]', shape: 'relationship equals=', value: 'x' }
  const reason = (...pairs: (typeof pair)[]) =>
    purposeOf(purposes, { kind: '', pairs, path: '/posts' }, 'body.totalDocs: Payload 1, Cargohold 0')?.reason
  expect(reason(pair)).toBeUndefined()
  expect(reason(pair, pair)).toStartWith('A relationship with an invalid id')
})

test('names documents that have another ID in every run', () => {
  const id = '6b30c492e74b3f5907373bdc'
  const other = '6b30c6a38566b64b9de49870'
  const ids = new Map([['posts', [1, id]]])
  const named = `/posts/document 2 of posts?where[a][all][0]=${other}`
  expect(nameIds(`/posts/${id}?where[a][all][0]=${other}`, ids)).toBe(named)
  expect(findIds(named, ids)).toBe(`/posts/${id}?where[a][all][0]=${other}`)
  expect(findIds('{ Post(id: "document 3 of posts") { id } }', ids)).toBe('{ Post(id: "document 3 of posts") { id } }')
})
