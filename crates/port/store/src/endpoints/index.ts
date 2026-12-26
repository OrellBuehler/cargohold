import type { Endpoint } from 'payload'
import { APIError, addDataAndFileToRequest } from 'payload'
import { z } from 'zod'

const WINDOW = 60_000

export const stats: Endpoint = {
  path: '/stats',
  method: 'get',
  handler: async (req) => {
    if (!req.user) {
      return Response.json({ error: 'Unauthorized' }, { status: 401 })
    }
    const from = req.query.from
      ? new Date(req.query.from as string)
      : new Date(Date.now() - 30 * 24 * 60 * WINDOW)
    const { docs } = await req.payload.find({
      collection: 'orders',
      limit: 0,
      where: { createdAt: { greater_than: from.toISOString() } },
      overrideAccess: true,
    })
    const byStatus = docs.reduce<Record<string, { count: number; total: number }>>((all, order) => {
      const entry = all[order.status] ?? { count: 0, total: 0 }
      entry.count += 1
      entry.total += order.total
      all[order.status] = entry
      return all
    }, {})
    return Response.json({ from: from.toISOString(), byStatus })
  },
}

export const contact: Endpoint = {
  path: '/contact',
  method: 'post',
  handler: async (req) => {
    await addDataAndFileToRequest(req)
    const { name, email, message } = (req.data ?? {}) as Record<string, string>
    if (!name || !email?.includes('@') || !message) {
      throw new APIError('Please fill in all fields', 400, undefined, true)
    }
    const doc = await req.payload.create({
      collection: 'messages',
      data: {
        name: name.trim(),
        email: email.toLowerCase(),
        message,
        ip: req.headers.get('x-forwarded-for')?.split(',')[0],
      },
      overrideAccess: true,
      req,
    })
    return Response.json({ success: true, id: doc.id }, { status: 201 })
  },
}

export const cancel: Endpoint = {
  path: '/:id/cancel',
  method: 'post',
  handler: async (req) => {
    const id = req.routeParams?.id as string
    let order
    try {
      order = await req.payload.findByID({
        collection: 'orders',
        id,
        overrideAccess: false,
        user: req.user,
        req,
      })
    } catch {
      return new Response('Not found', { status: 404 })
    }
    if (['sent', 'cancelled'].includes(order.status)) {
      return Response.json({ message: `Order is already ${order.status}` }, { status: 409 })
    }
    const updated = await req.payload.update({
      collection: 'orders',
      id,
      data: { status: 'cancelled', cancelledBy: req.user?.id },
      req,
      overrideAccess: true,
    })
    return Response.json(updated)
  },
}
