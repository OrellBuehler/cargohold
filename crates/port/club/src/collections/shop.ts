import type { CollectionConfig } from 'payload'
import { APIError, validations } from 'payload'
import { email, number, text } from 'payload/shared'
import { sql } from '@payloadcms/db-postgres'
import { nextNumber, lockedDatabase } from '../lib/db'
import { byTeam, countReads, details, draftOnly, errors, extremes, refused, types } from '../endpoints/shop'
import { freeGoods, shelfItems } from '../endpoints/shelves'
import { lookAround, ofNoKind, validLink } from '../endpoints/kinds'
import { counts, noteAll, notes, raw } from '../endpoints/notes'
import { keys, move, moveAll, tryMove } from '../endpoints/stock'

export const Numbers: CollectionConfig = {
  slug: 'numbers',
  access: { read: () => true },
  fields: [
    { name: 'key', type: 'text', required: true, unique: true },
    { name: 'value', type: 'number', required: true },
  ],
}

export const Goods: CollectionConfig = {
  slug: 'goods',
  access: { read: () => true },
  endpoints: [counts, freeGoods, keys, lookAround, move, moveAll, noteAll, notes, ofNoKind, raw, shelfItems, tryMove],
  fields: [
    {
      name: 'name',
      type: 'text',
      maxLength: 12,
      required: true,
      validate: (value, options) => {
        const valid = text(value, options)
        if (valid !== true) return valid
        return value?.startsWith('x') ? 'Not x' : true
      },
    },
    {
      name: 'stock',
      type: 'number',
      min: 0,
      validate: (value, options) => (value === 13 ? 'Not 13' : number(value, options)),
    },
    {
      name: 'contact',
      type: 'text',
      validate: (value, options) => (value ? email(value, options as never) : true),
    },
    {
      name: 'note',
      type: 'textarea',
      minLength: 3,
      validate: (value, options) => validations.textarea(value?.trim(), options),
    },
    { name: 'link', type: 'text' },
    { name: 'plain', type: 'text', maxLength: 5, validate: text },
  ],
  hooks: { beforeValidate: [validLink] },
}

export const Orders: CollectionConfig = {
  slug: 'orders',
  access: { create: () => true, delete: () => true, read: () => true, update: () => true },
  endpoints: [byTeam, countReads, details, draftOnly, errors, extremes, refused, types],
  fields: [
    { name: 'title', type: 'text' },
    { name: 'good', type: 'relationship', relationTo: 'goods' },
    { name: 'team', type: 'relationship', relationTo: 'teams' },
    { name: 'number', type: 'number' },
    { name: 'left', type: 'number' },
    { name: 'seen', type: 'json', virtual: true },
  ],
  hooks: {
    afterRead: [
      ({ collection, context, doc }) => {
        if (collection.upload || !collection.versions) return doc
        doc.seen = { count: context.count ?? null, isAuth: Boolean(collection.auth) }
        return doc
      },
    ],
    beforeChange: [
      async ({ data, originalDoc, req }) => {
        const db = await lockedDatabase(req)
        await db.execute(sql`SELECT pg_advisory_xact_lock(${2}::int, ${originalDoc?.id ?? 0}::int)`)
        return data
      },
      async ({ data, operation, req }) => {
        if (operation !== 'create') return data
        data.number = await nextNumber(req, 'orders')
        return data
      },
      async ({ data, operation, req }) => {
        if (operation !== 'create' || !data.good) return data
        const db = await lockedDatabase(req)
        const { rows } = await db.execute(
          sql`UPDATE "goods" SET "stock" = "stock" - 1 WHERE "id" = ${data.good} AND "stock" > 0 RETURNING "stock"`,
        )
        if (!rows?.length) throw new APIError('Sold out', 409, { good: data.good }, true)
        data.left = Number(rows[0].stock)
        return data
      },
    ],
    beforeOperation: [
      ({ args, operation, req }) => {
        const team = req.headers.get('x-team')
        if (operation === 'read' && team) {
          args.where = { and: [args.where ?? {}, { team: { equals: Number(team) } }] }
        }
        if (operation === 'update' && args.draft !== true && req.headers.get('x-draft')) {
          args.draft = true
        }
        return args
      },
      ({ args, req }) => {
        if (!req.headers.get('x-short')) return
        req.context.old = args.limit ?? null
        args.limit = 1
        delete args.sort
        args.where ??= {}
        args.where.title = { not_equals: 'Hidden' }
      },
      ({ args, operation, req }) => {
        const key = `count:${operation}`
        req.context[key] = Number(req.context[key] ?? 0) + 1
        req.context.count = req.context[key]
        if (!req.headers.get('x-flat')) return args
        return { ...args, depth: 0, select: { title: true, good: true, seen: true } }
      },
    ],
  },
  versions: { drafts: true },
}
