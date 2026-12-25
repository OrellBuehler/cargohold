import type { Endpoint } from 'payload'

export const search: Endpoint = {
  handler: async (req) => {
    const { searchParams } = new URL(req.url!)
    const text = searchParams.get('q')
    if (!text) {
      return Response.json({ message: 'Nothing to search for' }, { status: 400 })
    }
    const page = Number(searchParams.get('page')) || 1
    const result = await req.payload.find({
      collection: 'posts',
      limit: parseInt(searchParams.get('limit') ?? '10', 10),
      overrideAccess: false,
      page,
      user: req.user,
      where: { or: [{ title: { like: text } }, { slug: { equals: text } }] },
    })
    return Response.json(result, { headers: { 'Cache-Control': 'max-age=60' } })
  },
  method: 'get',
  path: '/search',
}
