import { expect, test } from 'bun:test'

import { askGraphQL, type Part, print, type Schema, shapesOf, smaller, withoutOrder } from './graphql.ts'
import { generator } from './random.ts'

const scalar = (name: string) => ({ kind: 'SCALAR', name })
const required = (name: string) => ({ kind: 'NON_NULL', name: null, ofType: scalar(name) })
const object = (name: string) => ({ kind: 'OBJECT', name })

const schema: Schema = new Map(
  [
    {
      fields: [
        { args: [], name: 'docAccessPost', type: object('Post') },
        { args: [{ name: 'draft', type: scalar('Boolean') }, { name: 'id', type: required('Int') }], name: 'Post', type: object('Post') },
      ],
      kind: 'OBJECT',
      name: 'Query',
    },
    {
      fields: [
        { args: [], name: 'title', type: scalar('String') },
        { args: [], name: 'parent', type: object('Post') },
      ],
      kind: 'OBJECT',
      name: 'Post',
    },
    ...['Boolean', 'Int', 'String'].map(scalar),
  ].map((type) => [type.name, type]),
)

const questions = Array.from({ length: 100 }, (_, seed) => askGraphQL(generator(seed), schema, [1, 2]))

test('asks for fields with the arguments they need', () => {
  for (const question of questions) {
    expect(print(question)).toMatch(/^\{ Post\(id: -?\d+(, draft: (true|false|null))?\) \{ .+ \} \}$/)
  }
})

test('shrinks a query without breaking it', () => {
  let question = questions.toSorted((a, b) => print(b).length - print(a).length)[0]!
  for (let next = smaller(question).next(); !next.done; next = smaller(question).next()) {
    question = next.value
  }
  expect(print(question)).toMatch(/^\{ Post\(id: -?\d+\) \{ (parent \{ )*(title|__typename) (\} )+\}$/)
})

test('names the type of each condition', () => {
  const where: Part = {
    brackets: '{}',
    items: [['title: ', { brackets: '{}', items: [['like: ', '"a"']], shapes: { 'like: ': 'Post_title_operator String' } }]],
  }
  const query: Part[] = [{ brackets: '{}', items: [['Posts', { brackets: '()', items: [['where: ', where]] }]] }]
  expect(shapesOf(query)).toEqual(['Post_title_operator String like: "a"'])
})

test('keeps only the order of documents', () => {
  expect(withoutOrder({ docs: [{ tags: ['b', 'a'] }, { tags: [] }] })).toEqual({ docs: [{ tags: ['a', 'b'] }, { tags: [] }] })
  expect(withoutOrder({ rows: [{ b: 1, a: 2 }, { a: 1, b: 2 }] })).toEqual({ rows: [{ a: 1, b: 2 }, { a: 2, b: 1 }] })
  const keys = ['f0000000-0000-4000-8000-000000000000', 'a0000000-0000-4000-8000-000000000000'].map((key) => ({ key }))
  expect(withoutOrder({ files: keys })).toEqual({ files: keys })
})
