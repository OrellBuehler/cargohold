import type { CollectionConfig } from 'payload'

import { addresses } from './addresses'
import { changes } from './changes'
import { codes } from './codes'
import { counters } from './counters'
import { country } from './country'
import { everyday } from './everyday'
import { failures } from './failures'
import { given } from './given'
import { kept } from './kept'
import { later } from './later'
import { lists } from './lists'
import { order } from './order'
import { packages } from './packages'
import { recursion } from './recursion'
import { schemas } from './schemas'
import { services } from './services'
import { shared } from './shared'
import { values } from './values'
import { waiting } from './waiting'

export const collections: CollectionConfig[] = [
  { slug: 'addresses', fields: [], hooks: { beforeChange: addresses } },
  { slug: 'values', fields: [], hooks: { beforeChange: values } },
  { slug: 'changes', fields: [], hooks: { beforeChange: changes } },
  { slug: 'codes', fields: [], hooks: { beforeChange: codes } },
  { slug: 'counters', fields: [], hooks: { beforeChange: counters } },
  { slug: 'country', fields: [], hooks: { beforeChange: country } },
  { slug: 'everyday', fields: [], hooks: { beforeChange: everyday } },
  { slug: 'failures', fields: [], hooks: { beforeChange: failures } },
  { slug: 'given', fields: [], hooks: { beforeChange: given } },
  { slug: 'kept', fields: [], hooks: { beforeChange: kept } },
  { slug: 'later', fields: [], hooks: { beforeChange: later } },
  { slug: 'lists', fields: [], hooks: { beforeChange: lists } },
  { slug: 'order', fields: [], hooks: { beforeChange: order } },
  { slug: 'packages', fields: [], hooks: { beforeChange: packages } },
  { slug: 'recursion', fields: [], hooks: { beforeChange: recursion } },
  { slug: 'schemas', fields: [], hooks: { beforeChange: schemas } },
  { slug: 'services', fields: [], hooks: { beforeChange: services } },
  { slug: 'shared', fields: [], hooks: { beforeChange: shared } },
  { slug: 'waiting', fields: [], hooks: { beforeChange: waiting } },
]
