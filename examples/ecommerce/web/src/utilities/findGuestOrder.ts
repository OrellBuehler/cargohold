import type { Order } from '@/payload-types'

import { payload } from './payload'

type Args = {
  accessToken: string
  email: string
  id: string
}

export const findGuestOrder = async ({ id, accessToken, email }: Args): Promise<Order | null> => {
  const response = await payload.request({
    json: { accessToken, email },
    method: 'POST',
    path: `/guest-orders/${encodeURIComponent(id)}`,
  })

  return (await response.json()).doc
}
