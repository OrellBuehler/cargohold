import type { FieldHook } from 'payload'

const replacements: Record<string, string> = { ä: 'ae', ö: 'oe', ü: 'ue', ß: 'ss' }

export const slugify = (value: string): string =>
  value
    .toLowerCase()
    .replace(/[äöüß]/g, (match) => replacements[match])
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')

export const formatSlug =
  (fallback: string): FieldHook =>
  ({ value, data, operation, originalDoc }) => {
    if (typeof value === 'string' && value.length > 0) {
      return slugify(value)
    }
    if (operation === 'create' || !originalDoc?.slug) {
      const fallbackData = data?.[fallback] || originalDoc?.[fallback]
      if (fallbackData && typeof fallbackData === 'string') {
        return slugify(fallbackData)
      }
    }
    return value
  }
