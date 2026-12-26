import { afterAll, expect, test } from 'bun:test'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'

import { review } from './review.ts'

const folder = await mkdtemp(path.join(tmpdir(), 'review-'))
afterAll(() => rm(folder, { recursive: true }))

const write = (name: string, text: string) => Bun.write(path.join(folder, name), text)

const reviewOne = async (name: string, browserSafe?: boolean) => {
  const component = `${name}#Test`
  const [result] = await review(
    { Test: browserSafe ? { browserSafe, component } : component },
    folder,
  )
  return (
    result && {
      browserSafe: result.browserSafe,
      files: result.files.map((file) => path.basename(file)),
      findings: result.findings.map(({ file, line }) => `${path.basename(file)}:${line}`),
    }
  )
}

const plugin = 'node_modules/@acme/plugin'
await write(`${plugin}/package.json`, `{ "name": "@acme/plugin", "exports": { "./*": "./*.js" } }`)
await write(`${plugin}/client.js`, `/* note */\nexport { Test } from './button.js'\n`)
await write(`${plugin}/button.js`, `'use client'\nexport const Test = () => null`)
await write(`${plugin}/rsc.js`, `export { Test } from './view.js'`)
await write(`${plugin}/view.js`, `import 'other'\nexport const Test = () => process.env.KEY`)
await write('node_modules/other/index.js', `export const other = process.env.OTHER`)

test('a client component needs no check', async () => {
  await write('client.tsx', `// note\n'use client'\nexport const Test = () => process.env.SECRET`)
  expect(await reviewOne('client.tsx')).toBeUndefined()
})

test('a component of a plugin that the build replaces needs no mark', async () => {
  const file = 'plugin-mcp/dist/views/Authorize/index.js'
  await write(file, `export const Test = () => process.env.KEY`)
  await write('replaced.js', `export { Test } from './${file}'`)
  expect(await reviewOne('replaced.js')).toBeUndefined()
})

test('a harmless server component still needs a mark', async () => {
  await write('plain.tsx', `export const Test = () => process.env.NEXT_PUBLIC_NAME`)
  const result = { files: ['plain.tsx'], findings: [] }
  expect(await reviewOne('plain.tsx')).toEqual({ ...result, browserSafe: false })
  expect(await reviewOne('plain.tsx', true)).toEqual({ ...result, browserSafe: true })
})

test('a component of an official plugin needs no mark', async () => {
  const official = 'node_modules/@payloadcms/plugin-test'
  await write(
    `${official}/package.json`,
    `{ "name": "@payloadcms/plugin-test", "exports": { "./*": "./*.js" } }`,
  )
  await write(`${official}/client.js`, `export const Test = () => null`)
  const result = { files: ['client.js'], findings: [] }
  expect(await reviewOne('@payloadcms/plugin-test/client')).toEqual({ ...result, browserSafe: true })
})

test('finds secrets, server modules and skipped access checks in all files it brings along', async () => {
  await write('client.tsx', `'use client'\nexport const Client = () => null`)
  await write('actions.ts', `'use server'\nexport const act = async () => {}`)
  await write('keys.json', `{}`)
  await write('tsconfig.json', `{ "compilerOptions": { "paths": { "@/*": ["./*"] } } }`)
  await write(
    'data.ts',
    `import { readFile } from 'fs/promises'
import 'server-only'
export const load = (payload) => payload.find({
  overrideAccess: false,
})
export const loadAll = (payload) => payload.find({ overrideAccess: true })
export const file = () => readFile('x')`,
  )
  await write(
    'server.tsx',
    `import type { Payload } from 'payload'
import { getPayload } from 'payload'
import { Client } from './client'
import { load } from '@/data'
import keys from './keys.json'
import { act } from './actions'
import { gone } from './gone'
const { SECRET } = process.env
export const Test = async ({ payload }) => {
  payload.db.drizzle
  await load(getPayload(), act, gone, keys, SECRET)
  return <Client />
}`,
  )
  const result = await reviewOne('server.tsx', true)
  expect(result!.files).toEqual(['server.tsx', 'data.ts', 'keys.json', 'actions.ts'])
  expect(result!.findings.toSorted()).toEqual([
    'actions.ts:1',
    'data.ts:1',
    'data.ts:2',
    'data.ts:6',
    'server.tsx:10',
    'server.tsx:2',
    'server.tsx:7',
    'server.tsx:8',
  ])
})

test('looks into the package of a component', async () => {
  expect(await reviewOne('@acme/plugin/client')).toBeUndefined()
  expect(await reviewOne('@acme/plugin/rsc')).toEqual({
    browserSafe: false,
    files: ['view.js'],
    findings: ['view.js:2'],
  })
})
