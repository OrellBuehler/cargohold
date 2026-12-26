import type { CollectionConfig } from 'payload'
import { addDuration, cleanUp, planBooking, protectPast, tellBooking } from '../hooks/booking'
import { checkLogin, describePhoto, namePhoto, showPhotos, writeNote } from '../hooks/photo'
import { roomEndpoints } from '../endpoints/rooms'
import { link } from '../fields/link'

export const Rooms: CollectionConfig = {
  slug: 'rooms',
  endpoints: roomEndpoints,
  labels: { singular: 'Room', plural: 'Rooms' },
  access: { read: () => true },
  fields: [
    { name: 'name', type: 'text', required: true, localized: true },
    {
      type: 'row',
      fields: [
        { name: 'open', type: 'text', defaultValue: '08:00' },
        { name: 'close', type: 'text' },
      ],
    },
    {
      type: 'tabs',
      tabs: [
        {
          label: 'Links',
          fields: [link({ disableLabel: true, appearances: false, overrides: { name: 'map' } })],
        },
      ],
    },
    { name: 'bookings', type: 'join', collection: 'bookings', on: 'room' },
  ],
}

export const Bookings: CollectionConfig = {
  slug: 'bookings',
  admin: { defaultColumns: ['code', 'start', 'room'], useAsTitle: 'code' },
  access: {
    create: ({ req: { user } }) => !!user,
    read: ({ req: { user } }) => {
      if (user?.roles?.includes('admin')) return true
      if (user) return { user: { equals: user.id } }
      return false
    },
  },
  hooks: {
    beforeChange: [planBooking],
    afterChange: [tellBooking],
    beforeDelete: [protectPast],
    afterDelete: [cleanUp],
    afterRead: [addDuration],
  },
  fields: [
    { name: 'code', type: 'text', admin: { readOnly: true } },
    { name: 'kind', type: 'radio', options: ['short', 'long'], defaultValue: 'short' },
    { name: 'start', type: 'date', required: true, defaultValue: () => new Date() },
    { name: 'end', type: 'date' },
    { name: 'room', type: 'relationship', relationTo: 'rooms', required: true },
    {
      name: 'user',
      type: 'relationship',
      relationTo: 'users',
      defaultValue: ({ user }) => user?.id,
    },
    {
      name: 'guests',
      type: 'number',
      validate: (value, { data, req }) =>
        data?.kind === 'short' && Number(value) > 4 ? req.t('validation:lessThanMax' as any) : true,
    },
  ],
}

export const Users: CollectionConfig = {
  slug: 'users',
  auth: {
    forgotPassword: {
      generateEmailSubject: ({ user }) => `Hello ${user?.name || 'there'}`,
      generateEmailHTML: ({ token, user }) =>
        `<p>Hi ${user.name},</p><a href="${process.env.WEBSITE_URL}/reset?token=${token}">Reset</a>`,
    },
  },
  hooks: {
    beforeOperation: [checkLogin],
    beforeLogin: [
      ({ user }) => {
        if (user.blocked) throw new Error('This account is blocked')
        return user
      },
    ],
    afterLogin: [
      async ({ req, user }) => {
        await req.payload.update({
          collection: 'users',
          id: user.id,
          data: { lastLogin: new Date().toISOString(), logins: (user.logins || 0) + 1 },
          req,
          overrideAccess: true,
        })
      },
    ],
  },
  fields: [
    { name: 'name', type: 'text' },
    { name: 'blocked', type: 'checkbox' },
    { name: 'lastLogin', type: 'date' },
    { name: 'logins', type: 'number' },
    { name: 'roles', type: 'select', hasMany: true, options: ['admin', 'user'], saveToJWT: true },
  ],
}

export const Photos: CollectionConfig = {
  slug: 'photos',
  upload: { staticDir: process.env.PHOTOS_DIR || 'photos' },
  hooks: {
    beforeOperation: [namePhoto, writeNote, describePhoto],
    afterOperation: [showPhotos],
  },
  fields: [
    { name: 'alt', type: 'text' },
    { name: 'note', type: 'text' },
    { name: 'originalName', type: 'text' },
    { name: 'hidden', type: 'checkbox' },
    {
      name: 'changes',
      type: 'array',
      fields: [
        { name: 'by', type: 'text' },
        { name: 'size', type: 'number' },
      ],
    },
  ],
}

export const Comments: CollectionConfig = {
  slug: 'comments',
  fields: [
    { name: 'booking', type: 'relationship', relationTo: 'bookings' },
    { name: 'text', type: 'textarea' },
  ],
}
