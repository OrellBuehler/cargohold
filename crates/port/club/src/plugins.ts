import type { CollectionBeforeChangeHook, CollectionConfig, Plugin } from 'payload'

const signed: CollectionBeforeChangeHook = ({ data, operation, req: { user } }) => {
  if (!user) return data
  return { ...data, changedBy: user.id, ...(operation === 'create' ? { madeBy: user.id } : {}) }
}

const withNames = (collection: CollectionConfig): CollectionConfig => ({
  ...collection,
  fields: [
    ...collection.fields,
    ...['madeBy', 'changedBy'].map((name) => ({
      name,
      type: 'relationship' as const,
      admin: { readOnly: true },
      relationTo: 'users' as const,
    })),
  ],
  hooks: { ...collection.hooks, beforeChange: [...(collection.hooks?.beforeChange ?? []), signed] },
})

export const namesIn =
  (...slugs: string[]): Plugin =>
  (config) => ({
    ...config,
    collections: config.collections?.map((own) => (slugs.includes(own.slug) ? withNames(own) : own)),
  })
