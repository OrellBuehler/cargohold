import type {
  CollectionAfterChangeHook,
  CollectionBeforeChangeHook,
  CollectionBeforeValidateHook,
} from 'payload'
import { APIError, ValidationError } from 'payload'
import { PriceError, calculateTotals } from '../utilities/price'

export const assignNumber: CollectionBeforeValidateHook = async ({ data, operation, req }) => {
  if (operation !== 'create' || !data) return data
  const year = new Date().getFullYear()
  const last = await req.payload.find({
    collection: 'orders',
    limit: 1,
    sort: '-number',
    where: { number: { like: `${year}-` } },
    req,
    overrideAccess: true,
  })
  const previous = last.docs[0]?.number
  const next = previous ? Number(previous.split('-')[1]) + 1 : 1
  return { ...data, number: `${year}-${String(next).padStart(5, '0')}` }
}

export const priceOrder: CollectionBeforeChangeHook = async ({ data, req, originalDoc }) => {
  const lines = await Promise.all(
    (data.lines ?? []).map(async (line) => {
      const id = typeof line.product === 'object' ? line.product.id : line.product
      const product = await req.payload.findByID({ collection: 'products', id, depth: 0, req, overrideAccess: true })
      if (product.stock < line.quantity) {
        throw new APIError(`${product.title} is sold out`, 409)
      }
      return { ...line, product: id, unitPrice: product.price }
    }),
  )
  const totals = calculateTotals(lines, data.country, data.discount)
  if (totals.total < 0) {
    throw new PriceError('A total cannot be negative')
  }
  return { ...data, lines, ...totals, previousTotal: originalDoc?.total ?? null }
}

export const reduceStock: CollectionAfterChangeHook = async ({
  doc,
  previousDoc,
  operation,
  req,
  context,
}) => {
  if (context.skipStock) return doc
  const isPaid = doc.status === 'paid' && previousDoc?.status !== 'paid'
  if (operation === 'update' && isPaid) {
    for (const { product, quantity } of doc.lines) {
      const id = typeof product === 'string' ? product : product.id
      const { stock } = await req.payload.findByID({ collection: 'products', id, req, overrideAccess: true })
      await req.payload.update({
        collection: 'products',
        id,
        data: { stock: Math.max(0, stock - quantity) },
        context: { skipStock: true },
        req,
        overrideAccess: true,
      })
    }
    try {
      await req.payload.sendEmail({
        to: doc.email,
        from: process.env.EMAIL_FROM,
        subject: `Order ${doc.number}`,
        html: `
          <h1>Thank you, ${doc.name}!</h1>
          <ul>
            ${doc.lines.map((line) => `<li>${line.quantity} x ${line.title}</li>`).join('')}
          </ul>
        `,
      })
    } catch (error) {
      req.payload.logger.error({ err: error, msg: `No email for order ${doc.number}` })
    }
  }
  return doc
}

export const checkDates: CollectionBeforeValidateHook = ({ data, req }) => {
  const errors = []
  if (data?.deliveryDate && new Date(data.deliveryDate) < new Date()) {
    errors.push({ path: 'deliveryDate', message: 'Must be in the future' })
  }
  if (data?.lines && data.lines.length > 50) {
    errors.push({ path: 'lines', message: 'At most 50 lines' })
  }
  if (errors.length > 0) {
    throw new ValidationError({ collection: 'orders', errors, req })
  }
  return data
}
