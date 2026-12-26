import type { CollectionConfig } from 'payload'

import { ownTenants } from '../access/ownTenants'
import { rememberTenant } from '../hooks/rememberTenant'

export const Users: CollectionConfig = {
  slug: 'users',
  access: { read: ownTenants },
  auth: true,
  fields: [
    { name: 'roles', type: 'select', hasMany: true, options: ['admin', 'editor'] },
    {
      name: 'tenants',
      type: 'array',
      fields: [{ name: 'tenant', type: 'relationship', relationTo: 'customers' }],
    },
    { name: 'tenant', type: 'relationship', relationTo: 'customers' },
    { name: 'projects', type: 'relationship', hasMany: true, relationTo: 'projects' },
  ],
  hooks: { afterLogin: [rememberTenant] },
}
