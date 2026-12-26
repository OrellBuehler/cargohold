import { mongooseAdapter } from '@payloadcms/db-mongodb'
import { lexicalEditor } from '@payloadcms/richtext-lexical'
import { azureStorage } from '@payloadcms/storage-azure'
import { gcsStorage } from '@payloadcms/storage-gcs'
import { buildConfig } from 'payload'
import { Downloads, Images, Memberships, Orders, Products, Users, others } from './collections'
import { contact } from './endpoints'
import { rate, remindNow, sync, view } from './endpoints/rates'
import { remind } from './jobs'

export default buildConfig({
  admin: { user: Users.slug },
  collections: [Users, Products, Orders, Memberships, Images, Downloads, ...others],
  cors: [process.env.WEBSITE_URL || ''].filter(Boolean),
  db: mongooseAdapter({
    autoPluralization: false,
    collation: { numericOrdering: true, strength: 2 },
    connectOptions: {
      dbName: process.env.DATABASE_NAME || 'store',
      maxPoolSize: 20,
      serverSelectionTimeoutMS: 5000,
    },
    disableFallbackSort: true,
    transactionOptions: false,
    url: process.env.DATABASE_URL || '',
    useJoinAggregations: true,
  }),
  editor: lexicalEditor(),
  endpoints: [contact, rate, view, sync, remindNow],
  jobs: { tasks: [remind], autoRun: [{ cron: '0 * * * *', queue: 'daily' }] },
  onInit: async (payload) => {
    const { totalDocs } = await payload.count({ collection: 'users', overrideAccess: true })
    if (totalDocs === 0) {
      await payload.create({
        collection: 'users',
        data: { email: 'admin@example.com', password: 'change-me', role: 'admin' },
        overrideAccess: true,
      })
      payload.logger.info('Created the first user')
    }
  },
  secret: process.env.PAYLOAD_SECRET || '',
  storage: [
    gcsStorage({
      acl: 'Public',
      bucket: process.env.GCS_BUCKET || '',
      collections: {
        images: {
          disablePayloadAccessControl: true,
          generateFileURL: ({ filename, prefix, size }) =>
            [process.env.IMAGE_URL, size?.name, prefix, filename].filter(Boolean).join('/'),
          prefix: 'images',
        },
      },
      options: {
        credentials: {
          client_email: process.env.GCS_EMAIL,
          private_key: process.env.GCS_KEY?.replace(/\\n/g, '\n'),
        },
        projectId: process.env.GCS_PROJECT,
      },
    }),
    azureStorage({
      allowContainerCreate: false,
      baseURL: process.env.AZURE_URL || '',
      clientUploads: {
        access: ({ collectionSlug, req }) =>
          collectionSlug === 'downloads' && req.user?.role === 'admin',
      },
      collections: { downloads: true },
      connectionString: process.env.AZURE_CONNECTION || '',
      containerAccess: 'private',
      containerName: 'downloads',
    }),
  ],
})
