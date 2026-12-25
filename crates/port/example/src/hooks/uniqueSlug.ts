import type { CollectionBeforeValidateHook } from 'payload'

import { ValidationError } from 'payload'

export const uniqueSlug: CollectionBeforeValidateHook = async ({ data, originalDoc, req }) => {
  if (!data?.slug) {
    return data
  }
  const existing = await req.payload.find({
    collection: 'posts',
    limit: 1,
    req,
    where: {
      and: [
        { slug: { equals: data.slug } },
        ...(originalDoc?.id ? [{ id: { not_equals: originalDoc.id } }] : []),
      ],
    },
  })
  if (existing.totalDocs > 0) {
    throw new ValidationError(
      { errors: [{ message: `Another post has the slug ${data.slug}`, path: 'slug' }] },
      req.t,
    )
  }
  return data
}
