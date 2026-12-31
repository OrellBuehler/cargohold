import type { Access, FieldAccess, PayloadRequest, Where } from 'payload'

export const ranks = ['guest', 'member', 'coach', 'board', 'admin'] as const
export type Rank = (typeof ranks)[number]

export const rankOf = (user: PayloadRequest['user']): number =>
  ranks.indexOf((user as { rank?: Rank } | null)?.rank ?? 'guest')

export const atLeast =
  (rank: Rank): Access =>
  ({ req: { user } }) =>
    rankOf(user) >= ranks.indexOf(rank)

const isAdmin: Access = ({ req: { user } }) => Boolean(user && 'rank' in user && user.rank === 'admin')

export const editors: Access = (args) => isAdmin(args) || atLeast('board')(args)

export const fieldAtLeast =
  (rank: Rank): FieldAccess =>
  ({ doc, req: { user } }) =>
    rankOf(user) >= ranks.indexOf(rank) || (!!user && doc?.id === user.id)

export const ownTeams: Access = async ({ req }) => {
  if (!req.user) return false
  if (rankOf(req.user) >= ranks.indexOf('board')) return true

  const { docs } = await req.payload.find({
    collection: 'teams',
    depth: 0,
    limit: 0,
    pagination: false,
    req,
    select: {},
    where: {
      or: [{ coaches: { contains: req.user.id } }, { members: { contains: req.user.id } }],
    },
    overrideAccess: true,
  })
  const ids = docs.map((team) => team.id)
  const conditions: Where[] = [{ visibility: { equals: 'everyone' } }]
  if (ids.length > 0) conditions.push({ team: { in: ids } })
  return { or: conditions }
}

export const activeMembers: Access = ({ req: { user } }) => {
  if (!user) return false
  const until = (user as { memberUntil?: string }).memberUntil
  return Boolean(until && new Date(until) > new Date())
}
