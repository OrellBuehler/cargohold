import type { CollectionConfig } from 'payload'

import { addresses } from './addresses'
import { before } from './before'
import { callers } from './callers'
import { changes } from './changes'
import { codes } from './codes'
import { copies } from './copies'
import { counters } from './counters'
import { country } from './country'
import { everyday } from './everyday'
import { failures } from './failures'
import { filled } from './filled'
import { shown } from './formats'
import { given } from './given'
import { groups } from './groups'
import { growing } from './growing'
import { integers } from './integers'
import { makers } from './makers'
import { missing } from './missing'
import { moments } from './moments'
import { moves } from './moves'
import { kept } from './kept'
import { known } from './known'
import { later } from './later'
import { lists } from './lists'
import { order } from './order'
import { numbers } from './numbers'
import { packages } from './packages'
import { recursion } from './recursion'
import { schemas } from './schemas'
import { several } from './several'
import { services } from './services'
import { shared } from './shared'
import { stored } from './stored'
import { texts } from './texts'
import { values } from './values'
import { waiting } from './waiting'

export const collections: CollectionConfig[] = [
  { slug: 'addresses', fields: [], hooks: { beforeChange: addresses } },
  { slug: 'values', fields: [], hooks: { beforeChange: values } },
  { slug: 'before', fields: [], hooks: { beforeChange: before } },
  { slug: 'changes', fields: [], hooks: { beforeChange: changes } },
  { slug: 'callers', fields: [], hooks: { beforeChange: callers } },
  { slug: 'codes', fields: [], hooks: { beforeChange: codes } },
  { slug: 'copies', fields: [], hooks: { beforeChange: copies } },
  { slug: 'counters', fields: [], hooks: { beforeChange: counters } },
  { slug: 'country', fields: [], hooks: { beforeChange: country } },
  { slug: 'everyday', fields: [], hooks: { beforeChange: everyday } },
  { slug: 'failures', fields: [], hooks: { beforeChange: failures } },
  { slug: 'filled', fields: [], hooks: { beforeChange: filled } },
  { slug: 'formats', fields: [], hooks: { beforeChange: shown } },
  { slug: 'given', fields: [], hooks: { beforeChange: given } },
  { slug: 'groups', fields: [], hooks: { beforeChange: groups } },
  { slug: 'growing', fields: [], hooks: { beforeChange: growing } },
  { slug: 'integers', fields: [], hooks: { beforeChange: integers } },
  { slug: 'makers', fields: [], hooks: { beforeChange: makers } },
  { slug: 'missing', fields: [], hooks: { beforeChange: missing } },
  { slug: 'moments', fields: [], hooks: { beforeChange: moments } },
  { slug: 'moves', fields: [], hooks: { beforeChange: moves } },
  { slug: 'kept', fields: [], hooks: { beforeChange: kept } },
  { slug: 'known', fields: [], hooks: { beforeChange: known } },
  { slug: 'later', fields: [], hooks: { beforeChange: later } },
  { slug: 'lists', fields: [], hooks: { beforeChange: lists } },
  { slug: 'order', fields: [], hooks: { beforeChange: order } },
  { slug: 'numbers', fields: [], hooks: { beforeChange: numbers } },
  { slug: 'packages', fields: [], hooks: { beforeChange: packages } },
  { slug: 'recursion', fields: [], hooks: { beforeChange: recursion } },
  { slug: 'schemas', fields: [], hooks: { beforeChange: schemas } },
  { slug: 'several', fields: [], hooks: { beforeChange: several } },
  { slug: 'services', fields: [], hooks: { beforeChange: services } },
  { slug: 'shared', fields: [], hooks: { beforeChange: shared } },
  { slug: 'stored', fields: [], hooks: { beforeChange: stored } },
  { slug: 'texts', fields: [], hooks: { beforeChange: texts } },
  { slug: 'waiting', fields: [], hooks: { beforeChange: waiting } },
]
