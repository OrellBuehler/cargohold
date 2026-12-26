import type { Access, FieldAccess, Where } from 'payload'
import { ROLES, checkRole, hasRole } from '../utilities/roles'

export const isAdmin: Access = ({ req: { user } }) => checkRole(['admin'], user)
export const isEditor: Access = ({ req }) => hasRole(req.user, ROLES.EDITOR)
export const isAdminField: FieldAccess = ({ req: { user } }) => hasRole(user, ROLES.ADMIN)
export const isAdminOrSelf: Access = ({ req: { user }, id }) => {
  if (!user) return false
  if (checkRole(['admin'], user)) return true
  return { id: { equals: user.id } }
}
export const byOrganization: Access = async ({ req }) => {
  const { user, payload } = req
  if (!user) return false
  const memberships = await payload.find({
    collection: 'memberships',
    where: { and: [{ user: { equals: user.id } }, { status: { equals: 'active' } }] },
    pagination: false,
    depth: 0,
    select: { organization: true },
    overrideAccess: true,
  })
  const ids = memberships.docs.map((membership) =>
    typeof membership.organization === 'object'
      ? membership.organization.id
      : membership.organization,
  )
  const query: Where = { organization: { in: ids } }
  if (req.query?.archived !== 'true') {
    query.archived = { not_equals: true }
  }
  return query
}
export const publishedOnly: Access = ({ req }) => {
  if (req.user?.collection === 'users') return true
  const now = new Date().toISOString()
  return {
    and: [
      { _status: { equals: 'published' } },
      { or: [{ publishedAt: { less_than_equal: now } }, { publishedAt: { exists: false } }] },
    ],
  }
}
