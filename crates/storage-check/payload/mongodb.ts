import * as payloadMongoDB from '@payloadcms/db-mongodb'

import { onStorage } from './adapter.js'

export * from '@payloadcms/db-mongodb'

export const mongooseAdapter = (args: any) =>
  onStorage(
    (url) => payloadMongoDB.mongooseAdapter({ ...args, url }),
    args.url,
    args.transactionOptions !== false,
  )
