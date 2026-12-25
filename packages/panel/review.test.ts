import { afterAll, expect, test } from 'bun:test'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'

import { review } from './review.ts'

const folder = await mkdtemp(path.join(tmpdir(), 'review-'))
afterAll(() => rm(folder, { recursive: true }))

const write = (name: string, text: string) => Bun.write(path.join(folder, name), text)

const reviewOne = async (name: string, browserSafe?: boolean) => {
  const component = `${path.join(folder, name)}#Test`
  const [result] = await review({ Test: browserSafe ? { browserSafe, component } : component })
  return (
    result && {
      browserSafe: result.browserSafe,
      files: result.files.map((file) => path.basename(file)),
      findings: result.findings.map(({ file, line }) => `${path.basename(file)}:${line}`),
    }
  )
}

test('a client component needs no check', async () => {
  await write('client.tsx', `// note\n'use client'\nexport const Test = () => process.env.SECRET`)
  expect(await reviewOne('client.tsx')).toBeUndefined()
})

test('a harmless server component still needs a mark', async () => {
  await write('plain.tsx', `export const Test = () => process.env.NEXT_PUBLIC_NAME`)
  const result = { files: ['plain.tsx'], findings: [] }
  expect(await reviewOne('plain.tsx')).toEqual({ ...result, browserSafe: false })
  expect(await reviewOne('plain.tsx', true)).toEqual({ ...result, browserSafe: true })
})

test('finds secrets, server modules and skipped access checks in all files it brings along', async () => {
  await write('client.tsx', `'use client'\nexport const Client = () => null`)
  await write('actions.ts', `'use server'\nexport const act = async () => {}`)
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
import { load } from './data'
import { act } from './actions'
import { gone } from './gone'
const { SECRET } = process.env
export const Test = async ({ payload }) => {
  payload.db.drizzle
  await load(getPayload(), act, gone, SECRET)
  return <Client />
}`,
  )
  const result = await reviewOne('server.tsx', true)
  expect(result!.files).toEqual(['server.tsx', 'data.ts', 'actions.ts'])
  expect(result!.findings.sort()).toEqual([
    'actions.ts:1',
    'data.ts:1',
    'data.ts:2',
    'data.ts:6',
    'server.tsx:2',
    'server.tsx:6',
    'server.tsx:7',
    'server.tsx:9',
  ])
})
