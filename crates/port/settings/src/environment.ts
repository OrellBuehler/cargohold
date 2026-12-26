export const isProduction = process.env.NODE_ENV === 'production'

export const serverURL = process.env.SERVER_URL || 'http://localhost:3000'

export const isOn = (name: string) => ['1', 'on', 'true'].includes(process.env[name] ?? '')

export const origins = (process.env.ORIGINS ?? '')
  .split(',')
  .map((origin) => origin.trim())
  .filter(Boolean)
