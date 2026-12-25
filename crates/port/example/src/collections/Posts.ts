import type { CollectionConfig } from 'payload'

import { visibleNow } from '../access/visibleNow'
import { deleteComments } from '../hooks/deleteComments'
import { readingTime } from '../hooks/readingTime'
import { slugFromTitle } from '../hooks/slugFromTitle'
import { tellWebsite } from '../hooks/tellWebsite'
import { uniqueSlug } from '../hooks/uniqueSlug'

export const Posts: CollectionConfig = {
  slug: 'posts',
  access: { read: visibleNow },
  fields: [
    { name: 'title', type: 'text', required: true },
    { name: 'slug', type: 'text', hooks: { beforeValidate: [slugFromTitle] }, index: true },
    { name: 'content', type: 'richText' },
    { name: 'readingTime', type: 'number' },
    { name: 'parent', type: 'relationship', relationTo: 'posts' },
    { name: 'publishedAt', type: 'date' },
    { name: 'expiresAt', type: 'date' },
  ],
  hooks: {
    afterChange: [tellWebsite],
    afterDelete: [deleteComments],
    beforeChange: [readingTime],
    beforeValidate: [uniqueSlug],
  },
}
