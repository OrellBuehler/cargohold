import type { Access } from 'payload'

export const visibleNow: Access = ({ req }) => {
  if (req.user) {
    return true
  }
  const now = new Date().toISOString()
  return {
    and: [
      { publishedAt: { less_than_equal: now } },
      { or: [{ expiresAt: { exists: false } }, { expiresAt: { greater_than: now } }] },
    ],
  }
}
