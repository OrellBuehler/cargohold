import type { CollectionAfterLoginHook } from 'payload'

import { generateCookie, getCookieExpiration, mergeHeaders } from 'payload'

export const rememberTenant: CollectionAfterLoginHook = async ({ req, user }) => {
  if (!user.tenant) {
    return user
  }
  const cookie = generateCookie({
    name: 'tenant',
    expires: getCookieExpiration({ seconds: 7200 }),
    path: '/',
    returnCookieAsObject: false,
    value: String(user.tenant),
  })
  const headers = new Headers({ 'Set-Cookie': cookie as string })
  req.responseHeaders = req.responseHeaders ? mergeHeaders(req.responseHeaders, headers) : headers
  return user
}
