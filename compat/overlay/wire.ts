export const toWire = (value: unknown, path = 'args', leaveOutFunctions = false): unknown => {
  if (value === undefined) {
    return { $undefined: true }
  }
  if (value === null || typeof value === 'string' || typeof value === 'boolean') {
    return value
  }
  if (typeof value === 'number') {
    return Number.isFinite(value) ? value : { $number: String(value) }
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
    return value.map((item, index) => toWire(item, `${path}[${index}]`, leaveOutFunctions))
  }
  if (typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value)
        .filter(
          ([, item]) => item !== undefined && !(leaveOutFunctions && typeof item === 'function'),
        )
        .map(([key, item]) => [key, toWire(item, `${path}.${key}`, leaveOutFunctions)]),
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
  if ('$number' in value) {
    return Number(value.$number)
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
