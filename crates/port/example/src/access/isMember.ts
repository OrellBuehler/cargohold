import type { Access } from 'payload'

export const isMember: Access = async ({ id, req: { payload, user } }) => {
  if (!user) {
    return false
  }
  if (user.roles?.includes('admin')) {
    return true
  }
  const { totalDocs } = await payload.count({
    collection: 'customers',
    where: { and: [{ members: { equals: user.id } }, { id: { equals: id } }] },
  })
  return totalDocs > 0
}
