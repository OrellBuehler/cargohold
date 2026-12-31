import path from 'path'
import { fileURLToPath } from 'url'
import { postgresAdapter } from '@payloadcms/db-postgres'
import { redirectsPlugin } from '@payloadcms/plugin-redirects'
import { lexicalEditor } from '@payloadcms/richtext-lexical'
import { buildConfig } from 'payload'
import { AuditLog, Events, News, Teams, Users } from './collections'
import { Goods, Numbers, Orders } from './collections/shop'
import { feed } from './endpoints/feeds'
import { fault, health } from './endpoints/health'
import { search } from './endpoints/members'
import { rights, settings, titles, totals } from './endpoints/stats'
import { Notice } from './globals/notice'
import { cleanUp, noteGood, remindMembers, report } from './jobs'
import { rememberError } from './lib/faults'
import { namesIn } from './plugins'

const dirname = path.dirname(fileURLToPath(import.meta.url))

export default buildConfig({
  admin: { user: Users.slug, importMap: { baseDir: path.resolve(dirname) } },
  blocks: [
    { slug: 'quote', fields: [{ name: 'text', type: 'text' }] },
    { slug: 'map', fields: [{ name: 'place', type: 'text' }] },
  ],
  collections: [Users, Teams, Events, News, AuditLog, Goods, Numbers, Orders],
  cookiePrefix: 'club',
  db: postgresAdapter({ pool: { connectionString: process.env.DATABASE_URL || '' } }),
  editor: lexicalEditor(),
  endpoints: [{ handler: feed, method: 'get', path: '/feed.xml' }, search, health, fault, rights, settings, titles, totals],
  globals: [Notice],
  hooks: { afterError: [rememberError] },
  jobs: {
    access: {
      run: ({ req }) =>
        !!req.user || req.headers.get('authorization') === `Bearer ${process.env.CRON_SECRET}`,
    },
    autoRun: [{ cron: '*/5 * * * *', queue: 'nightly' }],
    deleteJobOnComplete: true,
    tasks: [remindMembers, cleanUp, noteGood],
    workflows: [report],
  },
  localization: { defaultLocale: 'de', fallback: true, locales: ['de', 'en'] },
  plugins: [redirectsPlugin({ collections: ['news'] }), namesIn('goods', 'redirects')],
  secret: process.env.PAYLOAD_SECRET || '',
  typescript: { outputFile: path.resolve(dirname, 'payload-types.ts') },
})
