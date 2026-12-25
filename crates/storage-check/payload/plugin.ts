import type { Plugin } from 'vitest/config'

import path from 'node:path'

const adapter = path.join(import.meta.dirname, 'adapter.ts')

export const storagePlugin = (): Plugin => ({
  name: 'storage-check',
  enforce: 'pre',
  resolveId(source, importer) {
    if (
      process.env.STORAGE_CHECK_PROGRAM &&
      source === '@payloadcms/db-postgres' &&
      importer !== adapter
    ) {
      return adapter
    }
  },
})
