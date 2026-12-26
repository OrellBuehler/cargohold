import type { PayloadRequest } from 'payload'
import { APIError } from 'payload'
import { ZodError, type ZodType, z } from 'zod'

export class TooMany extends Error {
  constructor(count: number) {
    super(`Only ${count} are allowed`)
    this.name = 'TooMany'
  }
}

export async function readBody<T>(req: PayloadRequest, schema: ZodType<T>): Promise<T> {
  const body = await req.json?.().catch(() => null)
  const result = schema.safeParse(body)
  if (!result.success) {
    throw new APIError('Wrong request', 422, result.error.flatten().fieldErrors, true)
  }
  return result.data
}

export const listErrors = (error: ZodError) =>
  error.issues.map((issue) => ({ field: issue.path.join('.'), message: issue.message }))

export function answerError(error: unknown): Response {
  if (error instanceof z.ZodError) {
    return Response.json({ details: listErrors(error), error: 'Wrong input' }, { status: 400 })
  }
  if (error instanceof APIError) {
    return Response.json({ data: error.data, error: error.message }, { status: error.status })
  }
  if (error instanceof Error) {
    return Response.json({ error: error.message, name: error.name }, { status: 409 })
  }
  return Response.json({ error: 'Unknown' }, { status: 500 })
}
