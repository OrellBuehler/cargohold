import type { GlobalConfig } from 'payload'
import { link } from '../fields/link'

export const Settings: GlobalConfig = {
  slug: 'settings',
  access: {
    read: ({ req }) => Boolean(req.user),
    update: ({ req: { user } }) => !!user?.roles?.includes('admin'),
  },
  hooks: {
    beforeChange: [
      ({ data }) => {
        data.webhooks = data.webhooks?.map((hook) => ({
          ...hook,
          url: hook.url.replace(/\/$/, ''),
        }))
        return data
      },
    ],
    afterChange: [
      ({ doc, req }) => {
        req.payload.logger.info({ msg: 'Settings changed', by: req.user?.email })
        return doc
      },
    ],
  },
  fields: [
    link({ appearances: ['outline'] }),
    {
      name: 'webhooks',
      type: 'array',
      fields: [
        { name: 'url', type: 'text', required: true },
        { name: 'secret', type: 'text', access: { read: () => false } },
        { name: 'enabled', type: 'checkbox', defaultValue: true },
        {
          name: 'events',
          type: 'select',
          hasMany: true,
          options: ['booking.created', 'booking.updated'],
        },
      ],
    },
  ],
}
