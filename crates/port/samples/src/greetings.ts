export const greet = (name: string) => `Good day ${name}`

export function initials(name: string, separator = '') {
  const parts = name.split(' ').filter(Boolean)
  return parts.map((part) => part[0].toUpperCase()).join(separator)
}

export const LIMIT = 3

export const later = async (data) => {
  await Promise.resolve()
  return { ...data, isLater: true }
}

export default { fallback: (name: string) => name || 'nobody' }
