import { afterEach, beforeEach, expect, test } from 'bun:test'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'

import { record as recordTyped, type RecorderOptions } from './index.ts'

const record = (config: any, options: RecorderOptions): any => recordTyped(config, options)

let folder: string

beforeEach(() => {
  folder = mkdtempSync(path.join(tmpdir(), 'recorder-'))
})

afterEach(() => rmSync(folder, { recursive: true }))

const lines = (app = 'app'): any[] =>
  readFileSync(path.join(folder, `${app}.jsonl`), 'utf8')
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))

const request = (user?: unknown) => ({
  context: {},
  headers: new Headers({ 'X-Own': 'yes' }),
  payload: { secret: 'not recorded' },
  payloadAPI: 'REST',
  user,
})

test('writes what an access rule gets and answers', () => {
  const config = record(
    { collections: [{ slug: 'posts', access: { read: ({ req }: any) => Boolean(req.user) } }] },
    { folder },
  )
  expect(config.collections[0].access.read({ req: request({ id: 1 }) })).toBe(true)
  expect(lines()).toEqual([
    {
      args: [{ req: { api: 'REST', context: {}, headers: { 'x-own': 'yes' }, user: { id: 1 } } }],
      at: expect.any(String),
      function: 'collections.posts.access.read',
      result: true,
    },
  ])
})

test('keeps what a hook changes in its arguments', async () => {
  const hook = async ({ data }: any) => {
    data.title = 'changed'
  }
  const config = record(
    { collections: [{ slug: 'posts', hooks: { beforeChange: [hook] } }] },
    { folder },
  )
  await config.collections[0].hooks.beforeChange[0]({ data: { title: 'first' } })
  const [line] = lines()
  expect(line.function).toBe('collections.posts.hooks.beforeChange.0')
  expect(line.args).toEqual([{ data: { title: 'first' } }])
  expect(line.after).toEqual([{ data: { title: 'changed' } }])
})

test('writes errors and answers of endpoints', async () => {
  const config = record(
    {
      endpoints: [
        { handler: async () => Response.json({ ok: true }, { status: 201 }) },
        {
          handler: () => {
            throw new TypeError('No')
          },
        },
      ],
    },
    { app: 'folder/other', folder },
  )
  await config.endpoints[0].handler(request())
  await Bun.sleep(1)
  expect(() => config.endpoints[1].handler(request())).toThrow('No')
  const [first, second] = lines('folder/other')
  expect(first.result.$response).toMatchObject({ body: '{"ok":true}', status: 201 })
  expect(second.error).toEqual({ message: 'No', name: 'TypeError' })
})

test('tells undefined and null apart', () => {
  const fields = [{ name: 'title', validate: (value: unknown) => value === undefined }]
  const config = record({ collections: [{ slug: 'posts', fields }] }, { folder })
  config.collections[0].fields[0].validate(undefined, { data: { title: undefined } })
  config.collections[0].fields[0].validate(null, { data: { title: null } })
  expect(lines().map((line) => line.args)).toEqual([
    [{ $undefined: true }, { data: {} }],
    [null, { data: { title: null } }],
  ])
})

test('writes the body of a request and answers without a promise', async () => {
  const handler = (_: unknown) => new Response('done')
  const config = record({ endpoints: [{ handler }] }, { folder })
  const post = new Request('http://localhost', { body: '{"age":29}', method: 'POST' })
  config.endpoints[0]!.handler(Object.assign(post, { payload: {} }))
  await Bun.sleep(1)
  expect(await post.json()).toEqual({ age: 29 })
  expect(lines()[0]).toMatchObject({
    body: '{"age":29}',
    result: { $response: { body: 'done', status: 200 } },
  })
})

test('writes the same call once and leaves the config alone', () => {
  const read = () => true
  const plugin = () => {}
  const original = { collections: [{ slug: 'posts', access: { read } }], plugins: [plugin] }
  const config: any = record(original, { folder })
  config.collections[0].access.read({})
  config.collections[0].access.read({})
  expect(lines()).toHaveLength(1)
  expect(original.collections[0]!.access.read).toBe(read)
  expect(config.plugins[0]).toBe(plugin)
  expect(config.collections[0].access.read.name).toBe('read')
})

test('copies dates, cycles and unusual numbers', () => {
  const config = record({ globals: [{ slug: 'menu', access: { read: () => NaN } }] }, { folder })
  const data: any = { at: new Date(0), list: [undefined, 1n], none: undefined, nothing: null }
  data.self = data
  config.globals[0].access.read({ data })
  const [line] = lines()
  expect(line.args).toEqual([
    { data: { at: '1970-01-01T00:00:00.000Z', list: [null, '1'], nothing: null } },
  ])
  expect(line.result).toEqual({ $number: 'NaN' })
})
