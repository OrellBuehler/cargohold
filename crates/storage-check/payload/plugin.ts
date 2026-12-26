import type { Plugin } from 'vitest/config'

import path from 'node:path'

const adapters = new Map([
  ['@payloadcms/db-mongodb', path.join(import.meta.dirname, 'mongodb.ts')],
  ['@payloadcms/db-postgres', path.join(import.meta.dirname, 'adapter.ts')],
  ['@payloadcms/db-sqlite', path.join(import.meta.dirname, 'sqlite.ts')],
])

export const storagePlugin = (): Plugin => ({
  name: 'storage-check',
  enforce: 'pre',
  resolveId(source, importer) {
    const adapter = adapters.get(source)
    if (process.env.STORAGE_CHECK_PROGRAM && importer !== adapter) {
      return adapter
    }
  },
})
