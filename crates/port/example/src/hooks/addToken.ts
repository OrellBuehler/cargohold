import type { CollectionBeforeChangeHook } from 'payload'

import crypto from 'crypto'

export const addToken: CollectionBeforeChangeHook = async ({ data, operation, req }) => {
  if (operation === 'create') {
    if (req.user) {
      data.createdBy = req.user.id
    }
    const token = crypto.randomBytes(32).toString('hex')
    data.token = crypto.createHash('sha256').update(token).digest('hex')
  }
  return data
}
