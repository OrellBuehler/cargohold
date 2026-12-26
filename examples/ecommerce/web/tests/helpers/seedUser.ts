import { runInApp } from './app'

export const testUser = {
  email: 'dev@payloadcms.com',
  password: 'test',
}

/**
 * Seeds a test user for e2e admin tests.
 */
export async function seedTestUser(): Promise<void> {
  // Delete existing test user if any
  await cleanupTestUser()

  // Create fresh test user
  const data = { ...testUser, roles: ['admin'] }
  await runInApp('createDocuments', { documents: [{ data }], slug: 'users' })
}

/**
 * Cleans up test user after tests
 */
export async function cleanupTestUser(): Promise<void> {
  await runInApp('deleteDocuments', { slug: 'users', where: { email: { equals: testUser.email } } })
}
