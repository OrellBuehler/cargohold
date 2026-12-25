import * as errors from 'payload'

import { fromWire } from './wire.ts'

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
