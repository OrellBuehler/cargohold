import type { Endpoint, Payload } from 'payload'

import { rateLimit } from '../utilities/limit'

let token: string | null = null
let expires = 0
let isSyncing = false
let productCount: number | undefined
const rates = new Map<string, { until: number; value: number }>()
const views: Record<string, number> = {}

const getToken = async () => {
  if (token && Date.now() < expires) return token
  const response = await fetch(`${process.env.RATES_URL}/token`, {
    body: JSON.stringify({ key: process.env.RATES_KEY }),
    headers: { 'Content-Type': 'application/json' },
    method: 'POST',
  })
  if (!response.ok) throw new Error('No token')
  const data = await response.json()
  token = data.access_token
  expires = Date.now() + data.expires_in * 1000
  return token
}

export const getRate = async (currency: string) => {
  const cached = rates.get(currency)
  if (cached && cached.until > Date.now()) return cached.value
  const response = await fetch(`${process.env.RATES_URL}/rates/${currency}`, {
    headers: { Authorization: `Bearer ${await getToken()}` },
  })
  const { value } = await response.json()
  rates.set(currency, { until: Date.now() + 3_600_000, value })
  return value
}

const saveViews = async (payload: Payload) => {
  for (const [id, count] of Object.entries(views)) {
    const product = await payload.findByID({ id, collection: 'products', depth: 0, overrideAccess: true })
    await payload.update({
      id,
      collection: 'products',
      data: { views: (product.views ?? 0) + count },
      overrideAccess: true,
    })
    delete views[id]
  }
}

export const rate: Endpoint = {
  handler: async (req) => {
    const address = req.headers.get('x-forwarded-for')?.split(',')[0].trim() || 'unknown'
    const { remaining, success } = rateLimit(address, 30)
    if (!success) {
      return Response.json({ error: 'Too many requests' }, { status: 429 })
    }
    const currency = String(req.routeParams?.currency).toUpperCase()
    return Response.json(
      { currency, value: await getRate(currency) },
      { headers: { 'X-RateLimit-Remaining': String(remaining) } },
    )
  },
  method: 'get',
  path: '/rates/:currency',
}

export const view: Endpoint = {
  handler: async (req) => {
    const id = String(req.routeParams?.id)
    views[id] = (views[id] || 0) + 1
    if (Object.keys(views).length > 20) {
      await saveViews(req.payload)
    }
    productCount ??= (await req.payload.count({ collection: 'products', overrideAccess: true })).totalDocs
    return Response.json({ products: productCount, views: views[id] ?? 0 })
  },
  method: 'post',
  path: '/views/:id',
}

export const remindNow: Endpoint = {
  handler: async (req) => {
    if (req.user?.role !== 'admin') {
      return Response.json({ error: 'Forbidden' }, { status: 403 })
    }
    const days = Number(req.searchParams.get('days') ?? 7)
    const { taskSlug } = await req.payload.jobs.queue({
      input: { days },
      overrideAccess: true,
      queue: 'daily',
      task: 'remind',
    })
    const result = await req.payload.jobs.run({ overrideAccess: true, queue: 'daily' })
    return Response.json({ result, taskSlug })
  },
  method: 'post',
  path: '/remind',
}

export const sync: Endpoint = {
  handler: async (req) => {
    if (req.user?.role !== 'admin') {
      return Response.json({ error: 'Forbidden' }, { status: 403 })
    }
    if (isSyncing) {
      return Response.json({ error: 'Already running' }, { status: 409 })
    }
    isSyncing = true
    try {
      rates.clear()
      productCount = undefined
      for (const currency of ['EUR', 'USD']) {
        await getRate(currency)
      }
      await saveViews(req.payload)
    } catch (error) {
      req.payload.logger.error(error)
      return Response.json({ error: 'Failed' }, { status: 500 })
    } finally {
      isSyncing = false
    }
    return Response.json({ rates: [...rates.keys()] })
  },
  method: 'post',
  path: '/sync',
}
