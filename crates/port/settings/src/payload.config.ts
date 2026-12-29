import path from 'path'
import { fileURLToPath } from 'url'
import { postgresAdapter } from '@payloadcms/db-postgres'
import { sqliteAdapter } from '@payloadcms/db-sqlite'
import { nodemailerAdapter } from '@payloadcms/email-nodemailer'
import { resendAdapter } from '@payloadcms/email-resend'
import { redisKVAdapter } from '@payloadcms/kv-redis'
import { s3Storage } from '@payloadcms/storage-s3'
import { buildConfig } from 'payload'
import { Media, Notes, Posts, Reports, Users } from './collections'
import { isOn, isProduction, origins, requireEnv, serverURL, shop } from './environment'

const dirname = path.dirname(fileURLToPath(import.meta.url))

export default buildConfig({
  admin: {
    autoLogin:
      process.env.AUTO_LOGIN === 'true'
        ? { email: 'dev@example.com', password: 'test', prefillOnly: true }
        : false,
    importMap: { baseDir: path.resolve(dirname) },
    user: Users.slug,
  },
  collections: [
    Users,
    Posts,
    Media,
    ...(isOn('WITH_NOTES') ? [Notes] : []),
    process.env.WITH_REPORTS && Reports,
  ].filter((collection) => Boolean(collection)),
  cookiePrefix: process.env.COOKIE_PREFIX ?? 'shop',
  cors: [serverURL, process.env.SHOP_URL || ''].filter(Boolean),
  csrf: [requireEnv('FRONTEND_URL', 'http://localhost:3001'), ...origins],
  db: process.env.DATABASE_FILE
    ? sqliteAdapter({
        busyTimeout: 5000,
        client: { url: process.env.DATABASE_FILE },
        idType: 'uuid',
        push: !isProduction,
        transactionOptions: {},
      })
    : postgresAdapter({
        pool: {
          connectionString: process.env.DATABASE_URL || '',
          max: parseInt(process.env.CONNECTIONS || '10', 10),
        },
        push: !isProduction,
      }),
  debug: !isProduction,
  defaultDepth: Number(process.env.DEPTH) || 1,
  email: process.env.RESEND_API_KEY
    ? resendAdapter({
        apiKey: process.env.RESEND_API_KEY,
        defaultFromAddress: 'shop@example.com',
        defaultFromName: 'Shop',
      })
    : nodemailerAdapter({
        defaultFromAddress: process.env.MAIL_FROM || 'shop@example.com',
        defaultFromName: shop.name,
        skipVerify: !isProduction,
        transportOptions: {
          ...(process.env.SMTP_USER && {
            auth: { pass: process.env.SMTP_PASSWORD, user: process.env.SMTP_USER },
          }),
          host: process.env.SMTP_HOST,
          port: Number(process.env.SMTP_PORT),
          secure: process.env.SMTP_SECURE === 'true',
        },
      }),
  graphQL: { disable: isProduction, maxComplexity: isProduction ? 500 : 5000 },
  kv: redisKVAdapter({
    keyPrefix: 'shop:',
    redisURL: process.env.REDIS_URL || 'redis://localhost:6379',
  }),
  secret: requireEnv('PAYLOAD_SECRET', 'secret-of-the-settings-app'),
  serverURL,
  storage: process.env.S3_BUCKET
    ? [
        s3Storage({
          bucket: process.env.S3_BUCKET,
          collections: { media: { prefix: process.env.S3_PREFIX } },
          config: {
            credentials: {
              accessKeyId: process.env.S3_ACCESS_KEY_ID || '',
              secretAccessKey: process.env.S3_SECRET_ACCESS_KEY || '',
            },
            endpoint: process.env.S3_ENDPOINT,
            forcePathStyle: process.env.S3_FORCE_PATH_STYLE === 'true',
            region: process.env.S3_REGION || 'eu-central-1',
          },
          signedDownloads: isProduction ? { expiresIn: 600 } : false,
        }),
      ]
    : [],
  typescript: { outputFile: path.resolve(dirname, 'payload-types.ts') },
  upload: { limits: { fileSize: Number(process.env.UPLOAD_MB ?? 5) * 1_000_000 } },
  ...(process.env.SUPPORT_EMAIL && {
    globals: [
      {
        slug: 'support',
        fields: [{ name: 'email', type: 'email', defaultValue: process.env.SUPPORT_EMAIL }],
      },
    ],
  }),
})
