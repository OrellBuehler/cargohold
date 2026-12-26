import type { CollectionConfig } from 'payload'

import { changes } from './changes'
import { everyday } from './everyday'
import { later } from './later'
import { order } from './order'
import { recursion } from './recursion'
import { shared } from './shared'
import { values } from './values'

export const collections: CollectionConfig[] = [
  { slug: 'values', fields: [], hooks: { beforeChange: values } },
  { slug: 'changes', fields: [], hooks: { beforeChange: changes } },
  { slug: 'everyday', fields: [], hooks: { beforeChange: everyday } },
  { slug: 'later', fields: [], hooks: { beforeChange: later } },
  { slug: 'order', fields: [], hooks: { beforeChange: order } },
  { slug: 'recursion', fields: [], hooks: { beforeChange: recursion } },
  { slug: 'shared', fields: [], hooks: { beforeChange: shared } },
]
