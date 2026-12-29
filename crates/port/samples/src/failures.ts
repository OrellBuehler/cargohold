import { APIError, type CollectionBeforeChangeHook } from 'payload'

class Refused extends Error {
  code: string
  detail?: string
  constructor(message: string, code: string, detail?: string) {
    super(message)
    this.code = code
    this.detail = detail
  }
}

const isTaken = (error: unknown): boolean => {
  if (error === null || typeof error !== 'object') return false
  const { code, constraint, message } = error as { code?: string; constraint?: string; message?: string }
  if (code !== '23505') return false
  return typeof constraint === 'string' ? constraint === 'names' : !!message && message.includes('names')
}

const refuse = (name: string) => {
  if (name === 'x') throw new Refused('Key of names exists', '23505')
  if (name) throw new Refused('Key exists', '23503', `Key (name)=(${name})`)
  throw new APIError('Empty', 400)
}

export const failures: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    try {
      refuse(data.name)
    } catch (error) {
      if (isTaken(error)) {
        data.isKnown = true
        return data
      }
      throw error
    }
    return data
  },
  ({ data }) => {
    try {
      refuse(data.name)
    } catch (error) {
      data.kind = typeof error
      const { code, detail } = error as { code?: string; detail?: string }
      data.code = code
      data.detail = detail ?? 'none'
      data.hasCode = !!code && 'code' in (error as object)
      data.isRefused = error instanceof Refused
    }
    return data
  },
  ({ data }) => {
    try {
      JSON.parse(data.name)
    } catch (error) {
      if (typeof error === 'string') data.text = error
      else if (error && typeof error === 'object' && 'message' in error) data.isError = true
      data.code = (error as { code?: string }).code
      data.cause = (error as { cause?: { code?: string } }).cause?.code
    }
    return data
  },
]
