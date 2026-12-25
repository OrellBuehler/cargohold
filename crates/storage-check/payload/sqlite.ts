import * as payloadSQLite from '@payloadcms/db-sqlite'

import { onStorage } from './adapter.js'

export * from '@payloadcms/db-sqlite'

export const sqliteAdapter = (args: any) =>
  onStorage(payloadSQLite.sqliteAdapter(args), args.client.url, Boolean(args.transactionOptions))
