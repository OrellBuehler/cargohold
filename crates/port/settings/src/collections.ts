import type { CollectionConfig } from 'payload'
import { isProduction, serverURL } from './environment'

const SHOP = 'Corner shop'
const described = (description: string) => ({ description })

export const Users: CollectionConfig = {
  slug: 'users',
  auth: {
    cookies: {
      domain: process.env.COOKIE_DOMAIN,
      sameSite: isProduction ? 'None' : 'Lax',
      secure: isProduction,
    },
    lockTime: Number(process.env.LOCK_MINUTES || 10) * 60 * 1000,
    maxLoginAttempts: isProduction ? 5 : 0,
    tokenExpiration: process.env.SESSION === 'long' ? 7 * 24 * 60 * 60 : 7200,
    ...(process.env.API_KEYS === 'true' && { useAPIKey: true }),
  },
  fields: [{ name: 'name', type: 'text', required: isProduction }],
}

export const Posts: CollectionConfig = {
  slug: 'posts',
  admin: {
    description: `News of the ${SHOP}`,
    useAsTitle: 'title',
    ...(process.env.PREVIEW_SECRET
      ? { preview: ({ slug }) => `${serverURL}/preview/${slug}` }
      : {}),
  },
  fields: [
    { name: 'title', type: 'text', defaultValue: process.env.DEFAULT_TITLE },
    { name: 'slug', type: 'text', admin: described('Part of the address of the Corner shop.') },
    {
      name: 'place',
      type: 'select',
      admin: { description: 'Where the Corner shop shows it.' },
      options: [
        { label: 'Page of the Corner shop', value: 'page' },
        { label: 'Letter', value: 'letter' },
      ],
    },
    ...(process.env.WITH_PRICES ? [{ name: 'price', type: 'number' } as const] : []),
  ],
  versions: process.env.DRAFTS === 'off' ? false : { drafts: { autosave: isProduction } },
}

export const Notes: CollectionConfig = {
  slug: 'notes',
  fields: isProduction
    ? [{ name: 'text', type: 'textarea' }]
    : [
        { name: 'draft', type: 'textarea' },
        ...(process.env.WITH_PRICES ? [{ name: 'cost', type: 'number' } as const] : []),
      ],
}

export const Reports: CollectionConfig = {
  slug: 'reports',
  fields: [{ name: 'reason', type: 'text' }],
}

export const Media: CollectionConfig = { slug: 'media', fields: [], upload: true }
