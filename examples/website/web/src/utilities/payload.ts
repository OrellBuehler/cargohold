import type { Config } from '@/payload-types'

import { PayloadSDK } from '@payloadcms/sdk'
import { headers } from 'next/headers'

const baseURL = `${process.env.CARGOHOLD_URL || 'http://localhost:3001'}/api`

export const payload = new PayloadSDK<Config>({ baseURL })

/**
 * Asks as the user who sent this request. Drafts are only for people who are logged in.
 */
export const payloadAsUser = async () => {
  const cookie = (await headers()).get('cookie') || ''
  return new PayloadSDK<Config>({ baseInit: { headers: { cookie } }, baseURL })
}
