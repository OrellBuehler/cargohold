import type { PayloadRequest } from 'payload'

export const ROLES = {
  ADMIN: 'admin',
  EDITOR: 'editor',
  USER: 'user',
} as const

export type Role = (typeof ROLES)[keyof typeof ROLES]

export const hierarchy: Role[] = [ROLES.USER, ROLES.EDITOR, ROLES.ADMIN]

export const hasRole = (user: PayloadRequest['user'], role: Role): boolean => {
  if (!user || !('role' in user)) return false
  return hierarchy.indexOf(user.role as Role) >= hierarchy.indexOf(role)
}

export function checkRole(allRoles: Role[] = [], user?: any): boolean {
  if (user) {
    if (
      allRoles.some((role) => {
        return user?.roles?.some((individualRole) => {
          return individualRole === role
        })
      })
    )
      return true
  }

  return false
}
