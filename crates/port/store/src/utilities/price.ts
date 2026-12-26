export class PriceError extends Error {
  status = 400
  constructor(message: string) {
    super(message)
    this.name = 'PriceError'
  }
}

export const TAX_RATES = { CH: 8.1, DE: 19, AT: 20 }
const DEFAULT_COUNTRY = 'CH'

export type Line = { product: any; quantity: number; unitPrice?: number }

export const roundToFive = (amount: number) => Math.round(amount * 20) / 20

export function calculateTotals(
  lines: Line[],
  country = DEFAULT_COUNTRY,
  discount?: { type: 'percent' | 'fixed'; value: number },
) {
  const rate = TAX_RATES[country] ?? TAX_RATES[DEFAULT_COUNTRY]
  const subtotal = lines.reduce((sum, { quantity, unitPrice = 0 }) => sum + quantity * unitPrice, 0)
  let reduction = 0
  if (discount) {
    reduction =
      discount.type === 'percent'
        ? (subtotal * discount.value) / 100
        : Math.min(discount.value, subtotal)
  }
  const net = subtotal - reduction
  const tax = (net * rate) / 100
  return { subtotal, reduction, net, tax: Number(tax.toFixed(2)), total: roundToFive(net + tax) }
}
