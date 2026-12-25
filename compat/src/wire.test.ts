import { expect, test } from 'bun:test'

import { fromWire, toWire } from '../overlay/wire.ts'

test('values that JSON does not have survive the way to the server and back', () => {
  const value = {
    bytes: Buffer.from('cargo'),
    date: new Date('2026-01-02T03:04:05.678Z'),
    list: [1, undefined, null],
    missing: Number.NaN,
    most: -Infinity,
    nothing: null,
  }
  expect(fromWire(JSON.parse(JSON.stringify(toWire(value))))).toEqual(value)
})

test('keys without a value are left out', () => {
  expect(toWire({ here: 1, gone: undefined })).toEqual({ here: 1 })
})

test('a function cannot be sent', () => {
  expect(() => toWire({ where: { check: () => true } })).toThrow('args.where.check is a function')
})
