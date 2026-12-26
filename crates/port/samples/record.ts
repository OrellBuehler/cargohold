import { readFile, rm, writeFile } from 'node:fs/promises'
import path from 'node:path'

import { record } from '../../../packages/recorder/src/index.ts'
import documents from './documents.json'
import { collections } from './src/collections.ts'

const folder = path.resolve('crates/port/samples')
const file = path.join(folder, 'answers.jsonl')
await rm(file, { force: true })
const recorded = record({ collections }, { app: 'answers', folder })
for (const { slug, hooks } of recorded.collections) {
  for (const hook of hooks.beforeChange) {
    for (const data of documents) {
      try {
        await hook({ collection: { slug }, context: {}, data: structuredClone(data), operation: 'create' })
      } catch {}
    }
  }
}
const lines = await readFile(file, 'utf8')
await writeFile(file, lines.replaceAll(/"at":"[^"]+"/g, '"at":"2026-01-01T00:00:00.000Z"'))
