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

class Failed extends Error {
  constructor(message: string, options?: { cause?: unknown }) {
    super(message, options)
    this.name = 'Failed'
  }
}

const lacking = (what: string) => {
  const error = new Error(`${what} is missing`) as Error & { code?: string; status?: number }
  error.status = 404
  error.code = 'MISSING'
  return error
}

const textOf = (error: unknown) => (error instanceof Error ? `${error.name} (${error.message})` : String(error))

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
  ({ data }) => {
    const missing = lacking(data.name)
    data.missing = JSON.stringify(missing)
    data.status = missing.status
    data.text = `${missing}!`
    try {
      refuse(data.name)
    } catch (error) {
      const outer = new Failed('Refused', { cause: error })
      data.written = JSON.stringify({ error, name: data.name })
      data.outer = String(outer)
      data.json = JSON.stringify(outer)
      data.cause = (outer.cause as { code?: string }).code
      data.reason = (outer.cause as Error).message
      data.line = outer.stack?.split('\n')[0]
    }
    return data
  },
  async ({ data }) => {
    const check = async (name: string) => refuse(name)
    const results = await Promise.allSettled([check(data.name), check('x')])
    data.reasons = results.map((one) => (one.status === 'rejected' ? textOf(one.reason) : 'fine'))
    const [first] = results
    if (first.status === 'rejected' && data.name) throw first.reason
    return data
  },
  ({ data }) => {
    let last: Error | null = null
    for (const name of [data.name, 'y']) {
      try {
        refuse(name)
      } catch (error) {
        last = error as Error
      }
    }
    if (!last) throw new Error('Nothing failed')
    last.message = `Last: ${last.message}`
    throw Object.assign(new Failed(last.message), { status: 409, code: 'LAST' })
  },
  async ({ data }) => {
    const done: string[] = []
    let count = 0
    for (const { name, price } of data.items) {
      try {
        if (!price) continue
        if (name === 'b') await Promise.resolve(refuse(name))
        done.push(name)
        count++
      } catch (error) {
        done.push(textOf(error))
      }
      done.push('next')
    }
    data.done = { count, done }
    return data
  },
  ({ data }) => {
    const done: (number | string)[] = []
    let at = 0
    while (true) {
      at++
      try {
        if (at % 2) continue
        if (at > 7) break
        if (at === 4) refuse('four')
        done.push(at)
      } catch (error) {
        done.push(textOf(error))
      }
    }
    const first = (names: string[]) => {
      for (const name of names) {
        try {
          if (!name) continue
          if (name.length > 1) return name
          if (name === 'x') refuse(name)
        } catch (error) {
          return textOf(error)
        }
      }
      return 'none'
    }
    data.done = { done, firsts: [first(['', 'x', 'long']), first(['', 'long', 'x']), first([''])] }
    return data
  },
]
