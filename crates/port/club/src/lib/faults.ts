import type { AfterErrorHook, BasePayload } from 'payload'

type Fault = { cause?: unknown; code?: unknown; message?: unknown; name?: unknown; status?: unknown }

export const faultOf = (error: unknown): Fault | null => {
  let current = error
  let left = 4
  while (left > 0 && current !== null && typeof current === 'object') {
    const { cause, code } = current as Fault
    if (typeof code === 'string') return current as Fault
    current = cause
    left -= 1
  }
  return null
}

export const messagesOf = (error: unknown): string[] => {
  if (!error) return []
  const { cause, message } = error as Error
  return [message, ...messagesOf(cause)]
}

const worthKnowing = (error: unknown): unknown => {
  const { cause, name, status } = (error ?? {}) as Fault
  if (typeof status === 'number' && status < 500) return undefined
  return name === 'LockedError' && cause ? cause : error
}

export const rememberError: AfterErrorHook = async ({ collection, error, req }) => {
  const found = worthKnowing(error)
  if (found === undefined) return
  const { message, name } = found as Error
  await req.payload.kv.set('last-error', {
    code: (faultOf(found)?.code as string) ?? null,
    collection: collection?.slug ?? null,
    message,
    name,
  })
}

export const logsFor = (payload: Pick<BasePayload, 'logger'>) => {
  const at =
    (level: 'info' | 'warn') =>
    (parts: Record<string, unknown>, text: string): void =>
      payload.logger[level]({ ...parts, area: 'club' }, text)
  return { info: at('info'), warn: at('warn') }
}
