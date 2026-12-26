import crypto from 'crypto'
import type { PayloadRequest } from 'payload'

type Notification = { event: string; data: Record<string, unknown> }

export async function notify(req: PayloadRequest, { event, data }: Notification): Promise<void> {
  const settings = await req.payload.findGlobal({ slug: 'settings', depth: 0, req, overrideAccess: true })
  const hooks = (settings.webhooks ?? []).filter(
    (hook) => hook.events?.includes(event) && hook.enabled,
  )
  if (!hooks.length) return

  const body = JSON.stringify({ event, data, at: new Date().toISOString() })
  const results = await Promise.allSettled(
    hooks.map(async ({ url, secret }) => {
      const signature = crypto.createHmac('sha256', secret).update(body).digest('hex')
      const response = await fetch(url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-Signature': signature },
        body,
      })
      if (!response.ok) {
        throw new Error(`${url} answered with ${response.status}`)
      }
      return response.status
    }),
  )
  results.forEach((result, index) => {
    if (result.status === 'rejected') {
      req.payload.logger.error(`Webhook ${hooks[index].url} failed: ${result.reason.message}`)
    }
  })
}
