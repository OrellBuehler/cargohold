import type { CollectionConfig } from 'payload'
import { activeMembers, atLeast, fieldAtLeast, ownTeams, ranks } from '../access'
import { calendar, program } from '../endpoints/feeds'
import { finishOAuth, leave, requestLink, startOAuth, useLink } from '../endpoints/login'
import { importMembers, signUp } from '../endpoints/members'
import { audit, auditDelete, auditLogin, auditShape, keepUsedTeams } from '../hooks/audit'
import {
  age,
  avatar,
  fullName,
  hideForOthers,
  locate,
  memberNumber,
  oneEmail,
  rememberLogin,
  welcome,
} from '../hooks/members'

export const Users: CollectionConfig = {
  slug: 'users',
  access: { create: atLeast('board'), delete: atLeast('admin'), read: activeMembers },
  admin: { defaultColumns: ['name', 'email', 'rank'], useAsTitle: 'name' },
  auth: { cookies: { sameSite: 'Lax' }, tokenExpiration: 60 * 60 * 24 },
  endpoints: [startOAuth, finishOAuth, requestLink, useLink, leave, importMembers],
  fields: [
    { name: 'firstName', type: 'text' },
    { name: 'lastName', type: 'text' },
    { name: 'name', type: 'text', hooks: { afterRead: [fullName] }, virtual: true },
    { name: 'number', type: 'text', admin: { readOnly: true }, unique: true },
    { name: 'avatar', type: 'text', hooks: { afterRead: [avatar] } },
    {
      name: 'rank',
      type: 'select',
      access: { update: fieldAtLeast('admin') },
      defaultValue: 'guest',
      options: ranks.map((rank) => ({ label: rank.charAt(0).toUpperCase() + rank.slice(1), value: rank })),
      saveToJWT: true,
    },
    { name: 'language', type: 'select', options: ['de', 'en'] },
    { name: 'birthday', type: 'date' },
    { name: 'age', type: 'number', hooks: { afterRead: [age] }, virtual: true },
    {
      name: 'phone',
      type: 'text',
      validate: (value: null | string | undefined) =>
        !value || /^\+?[\d\s()/-]{7,20}$/.test(value) || 'Enter a phone number.',
    },
    {
      name: 'address',
      type: 'group',
      fields: [
        { name: 'street', type: 'text' },
        { name: 'zip', type: 'text' },
        { name: 'city', type: 'text' },
      ],
    },
    { name: 'location', type: 'point' },
    { name: 'memberUntil', type: 'date', saveToJWT: true },
    { name: 'reminded', type: 'checkbox' },
    { name: 'teams', type: 'relationship', hasMany: true, relationTo: 'teams' },
    { name: 'otherEmails', type: 'array', fields: [{ name: 'email', type: 'email' }] },
    { name: 'calendarToken', type: 'text', hidden: true },
    { name: 'linkHash', type: 'text', hidden: true },
    { name: 'linkExpires', type: 'date', hidden: true },
    { name: 'lastLogin', type: 'date' },
    { name: 'logins', type: 'json' },
  ],
  hooks: {
    afterChange: [audit, welcome],
    afterDelete: [auditDelete],
    afterLogin: [rememberLogin, auditLogin],
    afterRead: [hideForOthers],
    beforeChange: [memberNumber, locate],
    beforeValidate: [oneEmail],
  },
}

export const Teams: CollectionConfig = {
  slug: 'teams',
  admin: { useAsTitle: 'name' },
  fields: [
    { name: 'name', type: 'text', required: true },
    { name: 'coaches', type: 'relationship', hasMany: true, relationTo: 'users' },
    { name: 'members', type: 'relationship', hasMany: true, relationTo: 'users' },
  ],
  hooks: { afterChange: [audit, auditShape], beforeDelete: [keepUsedTeams] },
}

export const Events: CollectionConfig = {
  slug: 'events',
  access: { read: ownTeams },
  endpoints: [calendar, program, signUp],
  fields: [
    { name: 'title', type: 'text', localized: true, required: true },
    { name: 'start', type: 'date', required: true },
    {
      name: 'end',
      type: 'date',
      validate: (value, { siblingData }) => {
        const { start } = siblingData as { start?: string }
        if (value && start && new Date(value as string) < new Date(start)) {
          return 'The end is before the start.'
        }
        return true
      },
    },
    { name: 'place', type: 'text' },
    { name: 'places', type: 'number', min: 1 },
    { name: 'team', type: 'relationship', relationTo: 'teams' },
    {
      name: 'visibility',
      type: 'radio',
      admin: { condition: (data) => Boolean(data?.team) },
      defaultValue: ({ user }) => (user?.rank === 'coach' ? 'team' : 'everyone'),
      options: ['everyone', 'team'],
    },
    { name: 'guests', type: 'relationship', hasMany: true, relationTo: 'users' },
    { name: 'waiting', type: 'relationship', hasMany: true, relationTo: 'users' },
  ],
}

export const News: CollectionConfig = {
  slug: 'news',
  admin: {
    livePreview: {
      url: ({ data, req }) => `${process.env.SITE_URL}/${req.locale ?? 'de'}/news/${data.slug}`,
    },
    preview: (doc, { locale }) => `${process.env.SITE_URL}/${locale}/news/${doc.slug}?draft=true`,
    useAsTitle: 'title',
  },
  fields: [
    { name: 'title', type: 'text', localized: true, required: true },
    { name: 'slug', type: 'slug' },
    { name: 'content', type: 'richText' },
    { name: 'publishedAt', type: 'date' },
  ],
  hooks: { afterChange: [audit] },
  versions: { drafts: { autosave: { interval: 800 }, schedulePublish: true } },
}

export const AuditLog: CollectionConfig = {
  slug: 'audit-log',
  access: { create: () => false, delete: () => false, read: atLeast('board'), update: () => false },
  fields: [
    { name: 'action', type: 'text' },
    { name: 'slug', type: 'text' },
    { name: 'document', type: 'text', index: true },
    { name: 'user', type: 'relationship', relationTo: 'users' },
    { name: 'ip', type: 'text' },
    { name: 'changes', type: 'json' },
  ],
}
