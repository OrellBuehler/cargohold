import type { Endpoint } from 'payload'

import { APIError, addDataAndFileToRequest, parseCookies } from 'payload'

export const subscribe: Endpoint = {
  handler: async (req) => {
    await addDataAndFileToRequest(req)
    const { email, name } = req.data
    if (!email || !/^[^@\s]+@[^@\s]+$/.test(email)) {
      return Response.json({ errors: [{ message: 'This is no email address' }] }, { status: 422 })
    }
    const answer = await fetch('https://news.example.com/subscribe', {
      body: new URLSearchParams({ email, source: parseCookies(req.headers).get('source') || 'web' }),
      method: 'POST',
    })
    const result = await answer.json()
    if (answer.status >= 400) {
      throw new APIError(result.message || 'The newsletter did not answer', 502)
    }
    const customer = await req.payload.create({ collection: 'customers', data: { name, email }, req })
    return Response.json({ customer, result })
  },
  method: 'post',
  path: '/subscribe',
}
