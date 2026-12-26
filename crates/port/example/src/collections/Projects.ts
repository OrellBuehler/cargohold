import type { CollectionConfig } from 'payload'

import { planProject } from '../hooks/planProject'
import { syncMembers } from '../hooks/syncMembers'
import { tidyProject } from '../hooks/tidyProject'
import { welcomeMembers } from '../hooks/welcomeMembers'

export const Projects: CollectionConfig = {
  slug: 'projects',
  fields: [
    { name: 'title', type: 'text', required: true },
    { name: 'number', type: 'number' },
    { name: 'reference', type: 'text' },
    { name: 'parent', type: 'relationship', relationTo: 'projects' },
    { name: 'members', type: 'relationship', hasMany: true, relationTo: 'users' },
    { name: 'labels', type: 'text', hasMany: true },
    { name: 'start', type: 'date' },
    { name: 'due', type: 'date' },
    { name: 'review', type: 'date' },
    { name: 'rate', type: 'number' },
    {
      name: 'steps',
      type: 'array',
      fields: [
        { name: 'title', type: 'text' },
        { name: 'hours', type: 'number' },
        { name: 'cost', type: 'number' },
        { name: 'position', type: 'number' },
        { name: 'isMain', type: 'checkbox' },
      ],
    },
    {
      name: 'links',
      type: 'array',
      fields: [
        { name: 'url', type: 'text' },
        { name: 'checked', type: 'checkbox' },
      ],
    },
    { name: 'summary', type: 'text' },
    { name: 'lastStep', type: 'text' },
    { name: 'mainStep', type: 'number' },
    { name: 'code', type: 'text' },
    { name: 'counts', type: 'json' },
    { name: 'hasChild', type: 'checkbox' },
  ],
  hooks: {
    afterChange: [syncMembers, welcomeMembers],
    beforeChange: [tidyProject],
    beforeValidate: [planProject],
  },
}
