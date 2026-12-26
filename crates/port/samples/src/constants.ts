export const colors = {
  a: { hex: '#f00', names: ['red', 'rouge'] },
  b: { hex: '#00f', names: ['blue', 'bleu'] },
}

export enum Size {
  Small = 'a',
  Large = 'b',
}

export const MAX_ROWS = 3

export const rows = Array.from({ length: 50 }, (_, index) => ({ id: index, label: `Row ${index}` }))

export const isColor = (name: string) => name in colors

const order: Record<string, number> = { a: 2, b: 1 }

export default order
