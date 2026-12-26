import type { CollectionBeforeChangeHook, PayloadRequest } from 'payload'

const pathOf = async (id, req: PayloadRequest): Promise<string> => {
  const post = await req.payload.findByID({ collection: 'posts', id, depth: 0, req })
  if (!post.parent) {
    return `/${post.slug}`
  }
  return `${await pathOf(post.parent, req)}/${post.slug}`
}

export const pagePath: CollectionBeforeChangeHook = async ({ data, req }) => {
  data.path = data.parent ? `${await pathOf(data.parent, req)}/${data.slug}` : `/${data.slug}`
  return data
}
