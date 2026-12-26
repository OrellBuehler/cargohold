import * as payloadSQLite from '@payloadcms/db-sqlite'

import { onStorage } from './adapter.js'

export * from '@payloadcms/db-sqlite'

export const sqliteAdapter = (args: any) => {
  // Without transactions Payload keeps half of a write that fails, which cannot be compared
  const transactionOptions = args.transactionOptions ?? (process.env.STORAGE_CHECK_OTHER_URL && {})
  return onStorage(
    (url) =>
      payloadSQLite.sqliteAdapter({ ...args, client: { ...args.client, url }, transactionOptions }),
    args.client.url,
    Boolean(transactionOptions),
  )
}
