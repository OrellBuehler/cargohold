import { postgresAdapter } from '@payloadcms/db-postgres'
import { lexicalEditor } from '@payloadcms/richtext-lexical'
import { buildConfig } from 'payload'
import { Memberships, Orders, Products, Users, others } from './collections'
import { contact } from './endpoints'
import { remind } from './jobs'

export default buildConfig({
  admin: { user: Users.slug },
  collections: [Users, Products, Orders, Memberships, ...others],
  cors: [process.env.WEBSITE_URL || ''].filter(Boolean),
  db: postgresAdapter({ pool: { connectionString: process.env.DATABASE_URL } }),
  editor: lexicalEditor(),
  endpoints: [contact],
  jobs: { tasks: [remind], autoRun: [{ cron: '0 * * * *', queue: 'daily' }] },
  onInit: async (payload) => {
    const { totalDocs } = await payload.count({ collection: 'users' })
    if (totalDocs === 0) {
      await payload.create({
        collection: 'users',
        data: { email: 'admin@example.com', password: 'change-me', role: 'admin' },
      })
      payload.logger.info('Created the first user')
    }
  },
  secret: process.env.PAYLOAD_SECRET || '',
})
