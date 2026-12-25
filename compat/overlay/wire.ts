import * as errors from 'payload'

export const toWire = (value: unknown, path = 'args'): unknown => {
  if (value === undefined) {
    return { $undefined: true }
  }
  if (value === null || typeof value === 'string' || typeof value === 'boolean') {
    return value
  }
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) {
      throw new Error(`${path} is ${value}, which cannot be sent to Cargohold`)
    }
    return value
  }
  if (value instanceof Date) {
    return { $date: value.toISOString() }
  }
  if (value instanceof Uint8Array) {
    return { $bytes: Buffer.from(value).toString('base64') }
  }
  if (value instanceof Headers || value instanceof Map) {
    return Object.fromEntries(value)
  }
  if (Array.isArray(value)) {
    return value.map((item, index) => toWire(item, `${path}[${index}]`))
  }
  if (typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value)
        .filter(([, item]) => item !== undefined)
        .map(([key, item]) => [key, toWire(item, `${path}.${key}`)]),
    )
  }
  throw new Error(`${path} is a ${typeof value}, which cannot be sent to Cargohold`)
}

export const fromWire = (value: any): any => {
  if (value === null || typeof value !== 'object') {
    return value
  }
  if (Array.isArray(value)) {
    return value.map(fromWire)
  }
  if ('$undefined' in value) {
    return undefined
  }
  if ('$date' in value) {
    return new Date(value.$date)
  }
  if ('$bytes' in value) {
    return Buffer.from(value.$bytes, 'base64')
  }
  return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, fromWire(item)]))
}

const requestKeys = [
  'context',
  'fallbackLocale',
  'headers',
  'locale',
  'query',
  'transactionID',
  'user',
]

export const argsToWire = async (args: any) => {
  if (args === null || typeof args !== 'object' || Array.isArray(args) || !args.req) {
    return toWire(args)
  }
  const { req, ...rest } = args
  const transactionID = await req.transactionID
  const wireReq = Object.fromEntries(
    requestKeys.filter((key) => req[key] !== undefined).map((key) => [key, req[key]]),
  )
  return toWire({ ...rest, req: { ...wireReq, ...(transactionID ? { transactionID } : {}) } })
}

export const errorFromWire = (wire: any): Error => {
  const known = (errors as any)[wire.name]
  const prototype =
    typeof known === 'function' && known.prototype instanceof Error
      ? known.prototype
      : wire.status
        ? errors.APIError.prototype
        : Error.prototype
  const error = Object.create(prototype)
  const { name, message, data, isPublic, status } = wire
  Object.defineProperty(error, 'message', { configurable: true, value: message, writable: true })
  Object.defineProperty(error, 'stack', {
    configurable: true,
    value: `${name}: ${message}\n    in Cargohold`,
    writable: true,
  })
  Object.assign(error, { name, ...(status ? { data: fromWire(data), isPublic, status } : {}) })
  return error
}
