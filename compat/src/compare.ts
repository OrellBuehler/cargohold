export type Entry = {
  input: unknown
  kind: string
  output: unknown
  test: string
  testPath: string
}

const ignoredHeaders = new Set([
  'connection',
  'content-length',
  'date',
  'keep-alive',
  'transfer-encoding',
])

const time = /\d{4}-\d\d-\d\d[T ]\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d(?::?\d\d)?)?/g
const httpDate = /[A-Z][a-z]{2}, \d\d [A-Z][a-z]{2} \d{4} \d\d:\d\d:\d\d GMT/g
const jwt = /eyJ[\w-]+\.([\w-]+)\.[\w-]+/g
const uuid = /[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}/gi
const hex = /\b[0-9a-f]{16,}\b/gi

const idKey = /(^|\.)(id|_id|value|parent|_parent_id|doc|user)$|_id$|I[dD]s?$|\[\d+\]$/
const day = 24 * 60 * 60

const isRecent = (text: string) => {
  const at = Date.parse(text.replace(/^(\d{4}-\d\d-\d\d) /, '$1T'))
  return Math.abs(Date.now() - at) < 30 * day * 1000
}

const simplify = (text: string) =>
  text
    .replace(jwt, (_, body) => `<token ${tokenKeys(body)}>`)
    .replace(time, (match) => (isRecent(match) ? '<time>' : match))
    .replace(httpDate, (match) => (isRecent(match) ? '<time>' : match))
    .replace(uuid, '<uuid>')
    .replace(hex, (match) => `<hex ${match.length}>`)

const tokenKeys = (body: string) => {
  try {
    return Object.keys(JSON.parse(Buffer.from(body, 'base64url').toString()))
  } catch {
    return 'unreadable'
  }
}

const show = (value: unknown) => {
  const text = JSON.stringify(value) ?? 'nothing'
  return text.length > 160 ? `${text.slice(0, 160)}…` : text
}

export class Comparison {
  readonly differences: string[] = []
  private readonly left = new Map<unknown, unknown>()
  private readonly right = new Map<unknown, unknown>()

  compare(a: any, b: any, path: string): void {
    if (Object.is(a, b)) {
      return
    }
    if (Array.isArray(a) && Array.isArray(b)) {
      if (a.length !== b.length) {
        this.add(path, `${a.length} items`, `${b.length} items`)
        return
      }
      a.forEach((item, index) => this.compare(item, b[index], `${path}[${index}]`))
      return
    }
    if (a && b && typeof a === 'object' && typeof b === 'object' && !Array.isArray(a) && !Array.isArray(b)) {
      for (const key of new Set([...Object.keys(a), ...Object.keys(b)])) {
        if (path.endsWith('.headers') && ignoredHeaders.has(key)) {
          continue
        }
        if (!(key in a)) {
          this.add(`${path}.${key}`, undefined, b[key])
        } else if (!(key in b)) {
          this.add(`${path}.${key}`, a[key], undefined)
        } else {
          this.compare(a[key], b[key], `${path}.${key}`)
        }
      }
      return
    }
    if (typeof a === 'string' && typeof b === 'string' && simplify(a) === simplify(b)) {
      return
    }
    if (typeof a === 'number' && typeof b === 'number') {
      if (/\.(exp|iat)$/.test(path) && Math.abs(a - b) < day) {
        return
      }
      if (this.sameID(a, b, path)) {
        return
      }
    }
    this.add(path, a, b)
  }

  private add(path: string, a: unknown, b: unknown) {
    this.differences.push(`${path}: Payload ${show(a)}, Cargohold ${show(b)}`)
  }

  private sameID(a: number, b: number, path: string) {
    if (this.left.has(a) || this.right.has(b)) {
      return this.left.get(a) === b && this.right.get(b) === a
    }
    if (!Number.isInteger(a) || !Number.isInteger(b) || !idKey.test(path)) {
      return false
    }
    this.left.set(a, b)
    this.right.set(b, a)
    return true
  }
}

export const compareTranscripts = (payload: Entry[], cargohold: Entry[]) => {
  const comparison = new Comparison()
  const length = Math.max(payload.length, cargohold.length)
  for (let index = 0; index < length; index++) {
    const a = payload[index]
    const b = cargohold[index]
    if (!a || !b || a.kind !== b.kind) {
      comparison.differences.push(
        `step ${index + 1}: Payload ${a?.kind ?? 'nothing'}, Cargohold ${b?.kind ?? 'nothing'}`,
      )
      break
    }
    comparison.compare(a.output, b.output, a.kind)
  }
  return comparison.differences
}
