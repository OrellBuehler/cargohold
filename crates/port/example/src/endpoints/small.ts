import type { Endpoint } from 'payload'

export const contact: Endpoint = {
  handler: async (req) => {
    const data = await req.json()
    await req.payload.sendEmail({
      cc: ['sales@example.com'],
      replyTo: data.email,
      subject: data.subject || 'Contact',
      text: data.message,
      to: process.env.CONTACT_ADDRESS,
    })
    return Response.json({ success: true })
  },
  method: 'post',
  path: '/contact',
}

export const echo: Endpoint = {
  handler: async (req) =>
    new Response(await req.text(), { headers: { 'Content-Type': 'text/plain' }, status: 200 }),
  method: 'post',
  path: '/echo',
}

export const home: Endpoint = {
  handler: () => Response.redirect('https://example.com', 302),
  method: 'get',
  path: '/home',
}

export const latest: Endpoint = {
  handler: async (req) => {
    const { id } = req.routeParams
    const { docs } = await req.payload.find({
      collection: 'orders',
      limit: 1,
      sort: '-createdAt',
      where: { customer: { equals: id } },
    })
    req.responseHeaders = new Headers()
    req.responseHeaders.set('x-order', docs[0]?.number)
    return Response.json(docs[0] ?? null)
  },
  method: 'get',
  path: '/customers/:id/latest',
}
