import type { CollectionConfig } from 'payload'

import { isMember } from '../access/isMember'
import { addToken } from '../hooks/addToken'
import { welcome } from '../hooks/welcome'

export const Customers: CollectionConfig = {
  slug: 'customers',
  access: { read: isMember, update: isMember },
  fields: [
    { name: 'name', type: 'text', required: true },
    { name: 'email', type: 'email', required: true },
    { name: 'members', type: 'relationship', hasMany: true, relationTo: 'users' },
    { name: 'token', type: 'text', admin: { hidden: true } },
    { name: 'createdBy', type: 'relationship', relationTo: 'users' },
  ],
  hooks: { afterChange: [welcome], beforeChange: [addToken] },
}
