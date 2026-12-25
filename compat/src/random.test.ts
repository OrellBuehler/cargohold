import { expect, test } from 'bun:test'

import { ask, difference, generator, write } from './random.ts'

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

test('names the first difference', () => {
  expect(difference({ docs: [{ id: 1 }] }, { docs: [{ id: 1 }] }, 'body')).toBeUndefined()
  expect(difference({ docs: [{ id: 1 }] }, { docs: [{ id: 2 }] }, 'body')).toBe('body.docs.0.id: Payload 1, Cargohold 2')
  expect(difference({ a: null }, {}, 'body')).toBe('body.a: Payload null, Cargohold nothing')
  expect(difference([1], [1, 2], 'body')).toBe('body: Payload 1 items, Cargohold 2 items')
})
