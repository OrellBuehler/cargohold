import type { CollectionConfig, Field } from 'payload'
import {
  BlocksFeature,
  CodeBlock,
  lexicalEditor,
  lexicalHTMLField,
} from '@payloadcms/richtext-lexical'
import {
  byOrganization,
  isAdmin,
  isAdminField,
  isAdminOrSelf,
  isEditor,
  publishedOnly,
} from '../access'
import { cancel, stats } from '../endpoints'
import { assignNumber, checkDates, priceOrder, reduceStock } from '../hooks/order'
import { formatSlug } from '../utilities/slug'
import { ROLES, hierarchy } from '../utilities/roles'

const slugField = (from = 'title'): Field => ({
  name: 'slug',
  type: 'text',
  index: true,
  hooks: { beforeValidate: [formatSlug(from)] },
})

const statuses = [
  { value: 'open', label: 'Open', next: ['paid', 'cancelled'] },
  { value: 'paid', label: 'Paid', next: ['sent'] },
  { value: 'sent', label: 'Sent', next: [] },
  { value: 'cancelled', label: 'Cancelled', next: [] },
]

export const Users: CollectionConfig = {
  slug: 'users',
  auth: { tokenExpiration: 7200 },
  access: { create: isAdmin, delete: isAdmin, read: isAdminOrSelf, update: isAdminOrSelf },
  admin: { useAsTitle: 'email' },
  fields: [
    {
      name: 'role',
      type: 'select',
      options: hierarchy.map((role) => ({ value: role, label: role })),
      defaultValue: ROLES.USER,
      access: { update: isAdminField },
    },
    { name: 'roles', type: 'select', hasMany: true, options: Object.values(ROLES) },
    { name: 'firstName', type: 'text' },
    { name: 'lastName', type: 'text' },
    {
      name: 'fullName',
      type: 'text',
      virtual: true,
      hooks: {
        afterRead: [
          ({ siblingData }) =>
            [siblingData.firstName, siblingData.lastName].filter(Boolean).join(' '),
        ],
      },
    },
  ],
}

export const Products: CollectionConfig = {
  slug: 'products',
  access: { read: publishedOnly, create: isEditor, update: isEditor },
  versions: { drafts: true },
  fields: [
    { name: 'title', type: 'text', required: true },
    slugField(),
    {
      name: 'manual',
      type: 'richText',
      editor: lexicalEditor({
        features: ({ defaultFeatures }) => [
          ...defaultFeatures,
          BlocksFeature({ blocks: [CodeBlock({ defaultLanguage: 'sh', languages: { sh: 'Shell' } })] }),
        ],
      }),
    },
    lexicalHTMLField({ htmlFieldName: 'manualHtml', lexicalFieldName: 'manual', storeInDB: true }),
    {
      name: 'price',
      type: 'number',
      min: 0,
      validate: (value, { siblingData }) =>
        siblingData?.isFree || value > 0 ? true : 'A price is required',
    },
    { name: 'isFree', type: 'checkbox' },
    {
      name: 'stock',
      type: 'number',
      defaultValue: 0,
      admin: { condition: (_, { isFree }) => !isFree },
    },
    { name: 'views', type: 'number', admin: { readOnly: true } },
    {
      name: 'publishedAt',
      type: 'date',
      hooks: {
        beforeChange: [
          ({ siblingData, value }) =>
            siblingData._status === 'published' && !value ? new Date() : value,
        ],
      },
    },
    {
      name: 'related',
      type: 'relationship',
      relationTo: 'products',
      hasMany: true,
      filterOptions: ({ id }) => ({ id: { not_in: [id] } }),
    },
  ],
}

export const Orders: CollectionConfig = {
  slug: 'orders',
  access: { read: byOrganization, delete: () => false },
  endpoints: [cancel, stats],
  hooks: {
    beforeValidate: [assignNumber, checkDates],
    beforeChange: [priceOrder],
    afterChange: [reduceStock],
  },
  fields: [
    { name: 'number', type: 'text', unique: true, admin: { readOnly: true } },
    {
      name: 'status',
      type: 'select',
      options: statuses.map(({ value, label }) => ({ value, label })),
      defaultValue: statuses[0].value,
      validate: (value, { previousValue, operation }) => {
        if (operation !== 'update' || !previousValue || value === previousValue) return true
        const current = statuses.find((status) => status.value === previousValue)
        if (current?.next.includes(value as string)) return true
        return `An order cannot go from ${current?.label} to ${statuses.find((status) => status.value === value)?.label ?? value}`
      },
    },
    { name: 'organization', type: 'relationship', relationTo: 'organizations' },
    { name: 'archived', type: 'checkbox' },
    { name: 'email', type: 'email' },
    { name: 'country', type: 'text' },
    { name: 'deliveryDate', type: 'date' },
    {
      name: 'lines',
      type: 'array',
      fields: [
        { name: 'product', type: 'relationship', relationTo: 'products' },
        { name: 'title', type: 'text' },
        { name: 'quantity', type: 'number' },
        { name: 'unitPrice', type: 'number' },
      ],
    },
    { name: 'total', type: 'number' },
  ],
}

export const others: CollectionConfig[] = ['organizations', 'messages'].map((slug) => ({
  slug,
  fields: [{ name: 'name', type: 'text' }],
}))

export const Memberships: CollectionConfig = {
  slug: 'memberships',
  fields: [
    { name: 'user', type: 'relationship', relationTo: 'users' },
    { name: 'organization', type: 'relationship', relationTo: 'organizations' },
    { name: 'status', type: 'select', options: ['active', 'invited'] },
  ],
}

export const Images: CollectionConfig = {
  slug: 'images',
  access: { read: () => true },
  fields: [{ name: 'alt', type: 'text' }],
  upload: true,
}

export const Downloads: CollectionConfig = {
  slug: 'downloads',
  fields: [],
  upload: { mimeTypes: ['application/pdf'] },
}
