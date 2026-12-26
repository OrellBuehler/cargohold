import path from 'path'
import { fileURLToPath } from 'url'
import { postgresAdapter } from '@payloadcms/db-postgres'
import { buildConfig } from 'payload'
import { Notes, Posts, Reports, Users } from './collections'
import { isOn, isProduction, origins, serverURL } from './environment'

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
    ...(isOn('WITH_NOTES') ? [Notes] : []),
    process.env.WITH_REPORTS && Reports,
  ].filter((collection) => Boolean(collection)),
  cookiePrefix: process.env.COOKIE_PREFIX ?? 'shop',
  cors: [serverURL, process.env.SHOP_URL || ''].filter(Boolean),
  csrf: origins,
  db: postgresAdapter({
    pool: {
      connectionString: process.env.DATABASE_URL || '',
      max: parseInt(process.env.CONNECTIONS || '10', 10),
    },
    push: !isProduction,
  }),
  debug: !isProduction,
  defaultDepth: Number(process.env.DEPTH) || 1,
  graphQL: { disable: isProduction, maxComplexity: isProduction ? 500 : 5000 },
  secret: process.env.PAYLOAD_SECRET || '',
  serverURL,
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
