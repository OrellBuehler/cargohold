import path from 'path'
import { fileURLToPath } from 'url'
import { sqliteAdapter } from '@payloadcms/db-sqlite'
import { buildConfig } from 'payload'
import type { Config, Plugin } from 'payload'
import { Bookings, Comments, Photos, Rooms, Users } from './collections'
import { guardedEndpoints } from './endpoints/guarded'
import { requestEndpoints } from './endpoints/requests'
import { env } from './env'
import { Settings } from './globals/settings'

const dirname = path.dirname(fileURLToPath(import.meta.url))

const timestamps =
  (skip: string[] = []): Plugin =>
  (config: Config): Config => ({
    ...config,
    collections: (config.collections ?? []).map((collection) =>
      skip.includes(collection.slug)
        ? collection
        : {
            ...collection,
            fields: [
              ...collection.fields,
              {
                name: 'changedBy',
                type: 'relationship',
                relationTo: 'users',
                admin: { position: 'sidebar', readOnly: true },
                hooks: { beforeChange: [({ req }) => req.user?.id ?? null] },
              },
            ],
          },
    ),
  })

export default buildConfig({
  admin: { user: Users.slug, importMap: { baseDir: path.resolve(dirname) } },
  collections: [Rooms, Bookings, Users, Comments, Photos],
  db: sqliteAdapter({ client: { url: env.DATABASE_URL } }),
  endpoints: [...requestEndpoints, ...guardedEndpoints],
  globals: [Settings],
  localization: { locales: ['de', 'en'], defaultLocale: 'de', fallback: true },
  plugins: [timestamps(['comments'])],
  secret: env.PAYLOAD_SECRET,
  typescript: { outputFile: path.resolve(dirname, 'payload-types.ts') },
})
