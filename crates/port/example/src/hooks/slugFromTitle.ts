import type { FieldHook } from 'payload'

const format = (text: string): string =>
  text
    .toLowerCase()
    .trim()
    .replace(/\s+/g, '-')
    .replace(/[^\w-]+/g, '')

export const slugFromTitle: FieldHook = ({ data, value }) => {
  if (typeof value === 'string' && value.length > 0) {
    return format(value)
  }
  return data?.title ? format(data.title) : value
}
