import crypto from 'crypto'

export const hashToken = (token: string) => crypto.createHash('sha256').update(token).digest('hex')

export const newToken = () => crypto.randomBytes(32).toString('base64url')

export function sign(value: string, secret: string) {
  const signature = crypto.createHmac('sha256', secret).update(value).digest('base64url')
  return `${value}.${signature}`
}

export function unsign(signed: string, secret: string): null | string {
  const at = signed.lastIndexOf('.')
  if (at < 0) return null
  const value = signed.slice(0, at)
  return sign(value, secret) === signed ? value : null
}

export const gravatar = (email: string, size = 80) => {
  const hash = crypto.createHash('md5').update(email.trim().toLowerCase()).digest('hex')
  return `https://www.gravatar.com/avatar/${hash}?s=${size}&d=mp`
}
