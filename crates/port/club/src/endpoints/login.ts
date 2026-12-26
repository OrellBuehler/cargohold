import type { Endpoint, PayloadRequest, TypedUser } from 'payload'
import {
  APIError,
  createAuthToken,
  generateExpiredPayloadCookie,
  generatePayloadCookie,
} from 'payload'
import { hashToken, newToken, sign, unsign } from '../lib/tokens'

const provider = {
  authorize: 'https://login.example.com/oauth/authorize',
  token: 'https://login.example.com/oauth/token',
  user: 'https://login.example.com/userinfo',
}

const callbackUrl = () => `${process.env.SERVER_URL}/api/users/oauth/callback`

const signIn = async (req: PayloadRequest, user: TypedUser, redirectTo = '/admin') => {
  const collection = req.payload.collections.users.config
  const { token } = await createAuthToken({
    collectionConfig: collection,
    email: user.email!,
    req,
    user: { ...user, collection: 'users' },
  })
  const cookie = generatePayloadCookie({
    collectionAuthConfig: collection.auth,
    cookiePrefix: req.payload.config.cookiePrefix,
    token,
  })
  return new Response(null, {
    headers: { Location: redirectTo, 'Set-Cookie': cookie },
    status: 302,
  })
}

export const startOAuth: Endpoint = {
  handler: (req) => {
    const state = sign(newToken(), req.payload.secret)
    const url = new URL(provider.authorize)
    url.searchParams.set('client_id', process.env.OAUTH_CLIENT_ID || '')
    url.searchParams.set('redirect_uri', callbackUrl())
    url.searchParams.set('response_type', 'code')
    url.searchParams.set('scope', 'openid email profile')
    url.searchParams.set('state', state)
    return new Response(null, {
      headers: {
        Location: url.toString(),
        'Set-Cookie': `oauth-state=${state}; Path=/; HttpOnly; SameSite=Lax; Max-Age=600`,
      },
      status: 302,
    })
  },
  method: 'get',
  path: '/oauth/start',
}

export const finishOAuth: Endpoint = {
  handler: async (req) => {
    const { code, state } = req.query as { code?: string; state?: string }
    if (!code || !state || !unsign(state, req.payload.secret)) {
      throw new APIError('This login is not valid any more.', 400)
    }
    const response = await fetch(provider.token, {
      body: new URLSearchParams({
        client_id: process.env.OAUTH_CLIENT_ID || '',
        client_secret: process.env.OAUTH_CLIENT_SECRET || '',
        code,
        grant_type: 'authorization_code',
        redirect_uri: callbackUrl(),
      }),
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      method: 'POST',
    })
    if (!response.ok) {
      req.payload.logger.error(`Login failed: ${await response.text()}`)
      throw new APIError('The login provider did not answer.', 502)
    }
    const { access_token } = await response.json()
    const profile = await fetch(provider.user, {
      headers: { Authorization: `Bearer ${access_token}` },
    }).then((answer) => answer.json())
    if (!profile.email_verified) throw new APIError('Confirm your email address first.', 403)

    const { docs } = await req.payload.find({
      collection: 'users',
      depth: 0,
      limit: 1,
      req,
      where: { email: { equals: profile.email.toLowerCase() } },
      overrideAccess: true,
    })
    const user =
      docs[0] ??
      (await req.payload.create({
        collection: 'users',
        data: {
          email: profile.email.toLowerCase(),
          firstName: profile.given_name,
          lastName: profile.family_name,
          password: newToken(),
          rank: 'guest',
        },
        req,
        overrideAccess: true,
      }))
    return signIn(req, user as TypedUser)
  },
  method: 'get',
  path: '/oauth/callback',
}

export const requestLink: Endpoint = {
  handler: async (req) => {
    const { email } = (await req.json?.()) ?? {}
    if (typeof email !== 'string' || !/^\S+@\S+$/.test(email)) {
      return Response.json({ error: 'Enter an email address.' }, { status: 422 })
    }
    const { docs: [user] } = await req.payload.find({
      collection: 'users',
      limit: 1,
      where: { email: { equals: email.toLowerCase() } },
      overrideAccess: true,
    })
    if (user) {
      const token = newToken()
      await req.payload.update({
        id: user.id,
        collection: 'users',
        data: {
          linkExpires: new Date(Date.now() + 15 * 60 * 1000).toISOString(),
          linkHash: hashToken(token),
        },
        overrideAccess: true,
      })
      await req.payload.sendEmail({
        subject: 'Your login link',
        text: `Open this link in the next 15 minutes:\n\n${process.env.SERVER_URL}/api/users/link/${token}`,
        to: user.email,
      })
    }
    return Response.json({ message: 'If this address is known, a link is on its way.' })
  },
  method: 'post',
  path: '/link',
}

export const useLink: Endpoint = {
  handler: async (req) => {
    const token = req.routeParams?.token as string
    const { docs } = await req.payload.find({
      collection: 'users',
      depth: 0,
      limit: 1,
      showHiddenFields: true,
      where: {
        and: [
          { linkHash: { equals: hashToken(token) } },
          { linkExpires: { greater_than: new Date().toISOString() } },
        ],
      },
      overrideAccess: true,
    })
    const user = docs[0]
    if (!user) return Response.redirect(`${process.env.SERVER_URL}/login?error=expired`)
    await req.payload.update({
      id: user.id,
      collection: 'users',
      data: { linkExpires: null, linkHash: null },
      overrideAccess: true,
    })
    return signIn(req, { ...user, linkExpires: null, linkHash: null } as TypedUser, '/')
  },
  method: 'get',
  path: '/link/:token',
}

export const leave: Endpoint = {
  handler: async (req) => {
    if (!req.user) return Response.json({ error: 'Not logged in' }, { status: 401 })
    await req.payload.update({
      id: req.user.id,
      collection: 'users',
      data: { sessions: [] },
      overrideAccess: true,
    })
    const cookie = generateExpiredPayloadCookie({
      collectionAuthConfig: req.payload.collections['users'].config.auth,
      config: req.payload.config,
      cookiePrefix: req.payload.config.cookiePrefix,
    })
    const headers = new Headers()
    headers.append('Set-Cookie', cookie)
    headers.set('Clear-Site-Data', '"cookies"')
    return Response.json({ message: 'Good bye' }, { headers })
  },
  method: 'post',
  path: '/leave',
}
