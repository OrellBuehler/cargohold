export const isProduction = process.env.NODE_ENV === 'production'

export const serverURL = process.env.SERVER_URL || 'http://localhost:3000'

export const isOn = (name: string) => ['1', 'on', 'true'].includes(process.env[name] ?? '')

export const origins = (process.env.ORIGINS ?? '')
  .split(',')
  .map((origin) => origin.trim())
  .filter(Boolean)

export const requireEnv = (name: string, fallback: string): string => {
  const value = process.env[name] || (process.env.STRICT ? undefined : fallback)
  if (!value) throw new Error(`${name} is not set`)
  return value
}

const fail = (name: string): never => {
  throw new Error(`${name} is missing`)
}

export const shop = {
  mail: process.env.STRICT ? (process.env.MAIL_KEY ?? fail('MAIL_KEY')) : 'none',
  name: requireEnv('SHOP_NAME', 'Shop'),
}

for (const name of ['ORIGINS', 'SERVER_URL']) {
  if (process.env.STRICT && !process.env[name]) throw new Error(`${name} is missing`)
}

if (process.env.STRICT === 'maybe') {
  console.error('STRICT is on or off')
  process.exit(1)
}
