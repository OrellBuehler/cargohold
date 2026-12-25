import { expect, test } from 'bun:test'

import { configIn, split } from './suites.ts'

test('finds the config of a suite', () => {
  expect(configIn("test.suite('Sort', { config: './config.ts' }, () => {")).toBe('./config.ts')
  expect(
    configIn("test.suite(\n  'Sort',\n  { cron: false, config: './config.a.ts', db: 'all' },"),
  ).toBe('./config.a.ts')
  expect(configIn("const path = './b.ts'\ntest.suite('Sort', { config: path }, () => {")).toBe('./b.ts')
  expect(
    configIn(
      "const options: Options = {\n  config: './config.ts',\n  db: (a) => a !== 'd1',\n}\ntest.suite('Sort', options, () => {",
    ),
  ).toBe('./config.ts')
})

test('knows a suite without a config', () => {
  expect(configIn("test.suite('Dashboard', {}, () => {")).toBeUndefined()
})

test('refuses to guess', () => {
  expect(() => configIn("test.suite('Sort', getOptions(), () => {")).toThrow()
  expect(() => configIn("test.suite('Sort', { config: getPath() }, () => {")).toThrow()
})

test('keeps the suites together that share a storage service', async () => {
  const files = ['sort/int.spec.ts', 'storage-s3/int.spec.ts', 'kv/int.spec.ts', 'plugin-cloud-storage/int.spec.ts']
  const parts = await split(files, 2)
  expect(parts.flat().sort()).toEqual([...files].sort())
  const storage = parts.find((part) => part.includes('storage-s3/int.spec.ts'))
  expect(storage).toContain('plugin-cloud-storage/int.spec.ts')
})
