import type {
  CollectionAfterChangeHook,
  CollectionAfterDeleteHook,
  CollectionAfterLoginHook,
  CollectionBeforeDeleteHook,
  PayloadRequest,
} from 'payload'
import { APIError } from 'payload'

const ignored = new Set(['createdAt', 'id', 'updatedAt'])

const changedFields = (before: Record<string, unknown>, after: Record<string, unknown>) =>
  Object.keys(after)
    .filter((key) => !ignored.has(key))
    .filter((key) => JSON.stringify(before[key]) !== JSON.stringify(after[key]))
    .map((key) => ({ field: key, from: before[key] ?? null, to: after[key] ?? null }))

export const audit: CollectionAfterChangeHook = async ({
  collection,
  context,
  doc,
  operation,
  previousDoc,
  req,
}) => {
  if (context.skipAudit) return doc
  const changes = operation === 'update' ? changedFields(previousDoc, doc) : []
  if (operation === 'update' && changes.length === 0) return doc

  await req.payload.create({
    collection: 'audit-log',
    context: { skipAudit: true },
    data: {
      action: operation,
      changes,
      document: String(doc.id),
      ip: req.headers.get('x-forwarded-for')?.split(',')[0]?.trim() ?? null,
      slug: collection.slug,
      user: req.user?.id,
    },
    req,
    overrideAccess: true,
  })
  return doc
}

export const auditDelete: CollectionAfterDeleteHook = async ({ collection, doc, id, req }) => {
  await req.payload.create({
    collection: 'audit-log',
    data: {
      action: 'delete',
      changes: [{ field: 'title', from: doc.title ?? doc.name ?? doc.email, to: null }],
      document: String(id),
      slug: collection.slug,
      user: req.user?.id,
    },
    req,
    overrideAccess: true,
  })
}

export const keepUsedTeams: CollectionBeforeDeleteHook = async ({ id, req }) => {
  const [events, members] = await Promise.all([
    req.payload.count({ collection: 'events', req, where: { team: { equals: id } }, overrideAccess: true }),
    req.payload.count({ collection: 'users', req, where: { teams: { contains: id } }, overrideAccess: true }),
  ])
  const total = events.totalDocs + members.totalDocs
  if (total > 0) {
    const parts = [
      events.totalDocs && `${events.totalDocs} event${events.totalDocs === 1 ? '' : 's'}`,
      members.totalDocs && `${members.totalDocs} member${members.totalDocs === 1 ? '' : 's'}`,
    ].filter(Boolean)
    throw new APIError(`This team is still used by ${parts.join(' and ')}.`, 409)
  }
}

const sourceOf = (req: PayloadRequest) => {
  const { headers } = req as { headers?: Headers }
  if (!headers || typeof headers.get !== 'function') return `copied ${req.method}`
  return `sent with ${req.method}`
}

const note = async (req: PayloadRequest, action: string, slug: string, title: unknown) => {
  await req.payload.create({
    collection: 'audit-log',
    data: { action, changes: [{ title }], ip: sourceOf(req), slug, user: req.user?.id != null ? req.user.id : null },
    req,
    overrideAccess: true,
  })
}

export const auditLogin: CollectionAfterLoginHook = async ({ collection, req, user }) => {
  const signedIn = { ...req, user: { ...user, collection: collection.slug } } as PayloadRequest
  await note(signedIn, 'login', collection.slug, user.email)
  return user
}

export const auditShape: CollectionAfterChangeHook = async ({ collection, doc, operation, req }) => {
  if (operation !== 'create') return doc
  const title = collection.admin?.useAsTitle
  const people = collection.flattenedFields
    .filter((field) => field.type === 'relationship')
    .map((field) => field.name)
  await note(req, 'shape', collection.slug, `${title ? doc[title] : doc.id} without ${people.join(' and ')}`)
  return doc
}
