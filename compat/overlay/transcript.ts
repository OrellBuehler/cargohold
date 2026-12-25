import { appendFileSync } from 'node:fs'
import { expect } from 'vitest'

import { toWire } from './wire.ts'

const file = process.env.CARGOHOLD_TRANSCRIPT

export const recording = Boolean(file)

const readable = (value: unknown) => {
  try {
    return toWire(value)
  } catch (error) {
    return { $unreadable: (error as Error).message }
  }
}

export const record = (kind: string, input: unknown, output: unknown) => {
  if (file) {
    const { currentTestName, testPath } = expect.getState()
    appendFileSync(
      file,
      JSON.stringify({
        input: readable(input),
        kind,
        output: readable(output),
        test: currentTestName ?? '',
        testPath,
      }) + '\n',
    )
  }
}

const recordedError = (error: any) => ({
  error: {
    name: error?.name,
    data: error?.data,
    message: error?.message,
    status: error?.status,
  },
})

export const withMethods = <T extends object>(
  base: T,
  methods: string[],
  create: (method: string) => (...args: any[]) => unknown,
): T =>
  Object.assign(
    Object.create(base),
    Object.fromEntries(methods.map((method) => [method, create(method)])),
  )

export const recordCalls = <T extends object>(name: string, target: T, methods: string[]): T =>
  withMethods(target, methods, (method) => async (args?: any) => {
    const { req: _req, ...input } = args ?? {}
    try {
      const output = await (target as any)[method](args)
      record(`${name}.${method}`, input, output)
      return output
    } catch (error) {
      record(`${name}.${method}`, input, recordedError(error))
      throw error
    }
  })

const readJSON = (text: string) => {
  try {
    return JSON.parse(text)
  } catch {
    return text
  }
}

export const recordResponse = async (request: Request, response: Promise<Response>) => {
  const { pathname, search } = new URL(request.url)
  const answer = await response
  const text = await answer.clone().text()
  const body = answer.headers.get('content-type')?.includes('json') ? readJSON(text) : text
  const headers = {
    ...Object.fromEntries(answer.headers),
    'set-cookie': answer.headers.getSetCookie(),
  }
  record(
    `${request.method} ${decodeURIComponent(pathname)}`,
    { search },
    { body, headers, status: answer.status },
  )
  return answer
}
