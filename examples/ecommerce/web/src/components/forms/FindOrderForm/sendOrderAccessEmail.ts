'use server'

import { payload } from '@/utilities/payload'

type SendOrderAccessEmailArgs = {
  email: string
  orderID: string
}

type SendOrderAccessEmailResult = {
  success: boolean
  error?: string
}

export async function sendOrderAccessEmail({
  email,
  orderID,
}: SendOrderAccessEmailArgs): Promise<SendOrderAccessEmailResult> {
  await payload.request({
    json: { email, orderID },
    method: 'POST',
    path: '/guest-orders',
  })

  return { success: true }
}
