import type { Payload } from 'payload'

import { resetAndSeed } from '../__helpers/shared/clearAndSeed/resetAndSeed.js?real'

export const empty = async (payload: any, suite: string) => {
  await resetAndSeed({ alwaysSeed: true, payload: payload as Payload, suite })
  if (payload.db.name === 'postgres') {
    const tables = Object.keys(payload.db.tables).map((name) => `"${name.replaceAll('"', '""')}"`)
    await payload.db.execute({
      drizzle: payload.db.drizzle,
      raw: `TRUNCATE TABLE ${tables.join(', ')} RESTART IDENTITY CASCADE`,
    })
  }
}
