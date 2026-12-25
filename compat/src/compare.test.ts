import { describe, expect, test } from 'bun:test'

import { Comparison, compareTranscripts, type Entry } from './compare.ts'

const compare = (a: unknown, b: unknown) => {
  const comparison = new Comparison()
  comparison.compare(a, b, 'answer')
  return comparison.differences
}

const now = Date.now()
const recent = (offset: number) => new Date(now - offset).toISOString()
const token = (id: number) =>
  `eyJhbGciOiJIUzI1NiJ9.${Buffer.from(JSON.stringify({ id, exp: id })).toString('base64url')}.c2ln`

describe('accepts', () => {
  test('times of the run', () => {
    expect(compare({ createdAt: recent(0) }, { createdAt: recent(5000) })).toEqual([])
  })
  test('other IDs, as long as they stay the same', () => {
    expect(compare([{ id: 1 }, { parent: 1 }], [{ id: 7 }, { parent: 7 }])).toEqual([])
  })
  test('other tokens and random values', () => {
    expect(compare({ token: token(1) }, { token: token(2) })).toEqual([])
    expect(compare({ salt: 'ab'.repeat(32) }, { salt: 'cd'.repeat(32) })).toEqual([])
  })
  test('cookies of the run', () => {
    const cookie = (id: number) =>
      `payload-token=${token(id)}; Expires=${new Date(now + id * 1000).toUTCString()}; Path=/`
    expect(compare({ 'set-cookie': [cookie(1)] }, { 'set-cookie': [cookie(2)] })).toEqual([])
  })
  test('rows with a space in the time', () => {
    expect(compare(recent(0).replace('T', ' '), recent(1000).replace('T', ' '))).toEqual([])
  })
  test('transport headers', () => {
    expect(compare({ headers: {} }, { headers: { date: 'x' } })).toEqual([])
  })
})

describe('reports', () => {
  test('fixed times', () => {
    expect(compare('2001-01-01T00:00:00.000Z', '2001-01-02T00:00:00.000Z')).toHaveLength(1)
  })
  test('other cookie settings', () => {
    expect(compare('a=1; Path=/; HttpOnly', 'a=1; Path=/')).toHaveLength(1)
  })
  test('IDs that point somewhere else', () => {
    expect(compare([{ id: 1 }, { id: 2 }, { parent: 1 }], [{ id: 7 }, { id: 8 }, { parent: 8 }])).toHaveLength(1)
  })
  test('numbers that are no IDs', () => {
    expect(compare({ totalDocs: 1 }, { totalDocs: 2 })).toHaveLength(1)
  })
  test('null instead of a missing value', () => {
    expect(compare({ a: null }, {})).toHaveLength(1)
  })
  test('number instead of text', () => {
    expect(compare({ a: 1 }, { a: '1' })).toHaveLength(1)
  })
  test('random values of another length', () => {
    expect(compare({ salt: 'ab'.repeat(32) }, { salt: 'cd'.repeat(16) })).toHaveLength(1)
  })
  test('other status, header or missing step', () => {
    const entry = (output: unknown): Entry => ({ input: {}, kind: 'GET /api', output, test: '', testPath: '' })
    expect(compareTranscripts([entry({ status: 200 })], [entry({ status: 201 })])).toHaveLength(1)
    expect(
      compareTranscripts([entry({ headers: { vary: 'a' } })], [entry({ headers: {} })]),
    ).toHaveLength(1)
    expect(compareTranscripts([entry({})], [])).toHaveLength(1)
  })
})
