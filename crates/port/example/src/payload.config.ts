import { postgresAdapter, postgresUnaccent } from '@payloadcms/db-postgres'
import { lexicalEditor } from '@payloadcms/richtext-lexical'
import { buildConfig } from 'payload'

import { Customers } from './collections/Customers'
import { Orders } from './collections/Orders'
import { Posts } from './collections/Posts'
import { Projects } from './collections/Projects'
import { Users } from './collections/Users'
import { downloadOrders } from './endpoints/downloadOrders'
import { importOrders } from './endpoints/importOrders'
import { inviteMember, showMember } from './endpoints/members'
import { paid } from './endpoints/paid'
import { revenue } from './endpoints/revenue'
import { search } from './endpoints/search'
import { contact, echo, home, latest } from './endpoints/small'
import { subscribe } from './endpoints/subscribe'

export default buildConfig({
  collections: [Users, Customers, Orders, Posts, Projects],
  db: postgresAdapter({
    disableCreateDatabase: true,
    extensions: ['unaccent'],
    pool: { connectionString: process.env.DATABASE_URL, idleTimeoutMillis: 30000, max: 20 },
    query: { operatorHandlers: [postgresUnaccent()] },
    readReplicas: [process.env.DATABASE_REPLICA_URL || ''],
    readReplicasAfterWriteInterval: 5000,
    schemaName: 'shop',
    transactionOptions: false,
  }),
  editor: lexicalEditor(),
  endpoints: [
    contact,
    downloadOrders,
    echo,
    home,
    importOrders,
    inviteMember,
    latest,
    paid,
    revenue,
    search,
    showMember,
    subscribe,
  ],
  globals: [
    {
      slug: 'settings',
      fields: [
        { name: 'sendsEmails', type: 'checkbox' },
        { name: 'senders', type: 'array', fields: [{ name: 'address', type: 'email' }] },
      ],
    },
  ],
  jobs: {
    tasks: [
      {
        slug: 'sync',
        handler: async ({ input, req }) => {
          const answer = await fetch(`${process.env.STOCK_URL}/orders/${input.order}`, {
            headers: { Authorization: `Bearer ${process.env.STOCK_KEY}` },
            signal: AbortSignal.timeout(5000),
          })
          if (!answer.ok) {
            throw new Error(`The stock answered with ${answer.status}: ${await answer.text()}`)
          }
          const { state } = await answer.json()
          await req.payload.update({
            id: input.order,
            collection: 'orders',
            data: { state },
            req,
          })
          return { output: { state } }
        },
        inputSchema: [{ name: 'order', type: 'number', required: true }],
        outputSchema: [{ name: 'state', type: 'text' }],
      },
    ],
  },
  secret: process.env.PAYLOAD_SECRET || '',
})
