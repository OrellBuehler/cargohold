import type { CollectionConfig } from 'payload'

import { changes } from './changes'
import { everyday } from './everyday'
import { recursion } from './recursion'
import { values } from './values'

export const collections: CollectionConfig[] = [
  { slug: 'values', fields: [], hooks: { beforeChange: values } },
  { slug: 'changes', fields: [], hooks: { beforeChange: changes } },
  { slug: 'everyday', fields: [], hooks: { beforeChange: everyday } },
  { slug: 'recursion', fields: [], hooks: { beforeChange: recursion } },
]
