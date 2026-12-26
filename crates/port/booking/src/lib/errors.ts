import { APIError } from 'payload'

export class QuotaError extends APIError {
  constructor(
    limit: number,
    public readonly used = limit,
  ) {
    super(`You can only create ${limit} bookings, you have ${used}`, 429, { limit, used }, true)
    this.name = 'QuotaError'
  }
}

export class ClosedError extends Error {
  readonly code = 'CLOSED'
  status: number
  constructor(day: string, options?: { status?: number }) {
    super('Closed on ' + day)
    this.status = options?.status ?? 422
    Object.setPrototypeOf(this, ClosedError.prototype)
  }
}
