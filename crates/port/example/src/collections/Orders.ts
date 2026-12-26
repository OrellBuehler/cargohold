import type { CollectionConfig } from 'payload'

import { addTotal } from '../hooks/addTotal'
import { announceOrder } from '../hooks/announceOrder'
import { countOrders } from '../hooks/countOrders'
import { logState } from '../hooks/logState'
import { mergeItems } from '../hooks/mergeItems'
import { queueSync } from '../hooks/queueSync'

export const Orders: CollectionConfig = {
  slug: 'orders',
  fields: [
    { name: 'number', type: 'text', hooks: { beforeValidate: [countOrders] }, unique: true },
    { name: 'customer', type: 'relationship', relationTo: 'customers' },
    { name: 'state', type: 'select', defaultValue: 'open', options: ['open', 'paid', 'sent'] },
    {
      name: 'items',
      type: 'array',
      fields: [
        { name: 'title', type: 'text' },
        { name: 'price', type: 'number' },
        { name: 'quantity', type: 'number' },
      ],
    },
    { name: 'total', type: 'number' },
    { name: 'payment', type: 'text' },
    { name: 'log', type: 'json' },
  ],
  hooks: {
    afterChange: [announceOrder, queueSync],
    beforeChange: [mergeItems, addTotal, logState],
  },
}
