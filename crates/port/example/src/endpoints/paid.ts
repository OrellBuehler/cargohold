import type { Endpoint } from 'payload'

import { createHmac } from 'crypto'

export const paid: Endpoint = {
  handler: async (req) => {
    const body = await req.text()
    const signature = createHmac('sha256', process.env.PAYMENT_SECRET || '').update(body).digest('hex')
    if (req.headers.get('x-signature') !== signature) {
      return new Response('Wrong signature', { status: 401 })
    }
    const event = JSON.parse(body)
    switch (event.type) {
      case 'payment.done':
        await req.payload.update({
          collection: 'orders',
          data: { state: 'paid' },
          where: { payment: { equals: event.data.id } },
        })
        break
      case 'payment.failed':
        req.payload.logger.warn(`Payment ${event.data.id} failed`)
        break
      default:
        return new Response(null, { status: 204 })
    }
    return Response.json({ received: true })
  },
  method: 'post',
  path: '/paid',
}
