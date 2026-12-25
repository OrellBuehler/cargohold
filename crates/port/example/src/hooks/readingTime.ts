import type { CollectionBeforeChangeHook } from 'payload'

export const readingTime: CollectionBeforeChangeHook = ({ data }) => {
  const words = JSON.stringify(data.content ?? '').split(' ').length
  data.readingTime = Math.ceil(words / 200)
  return data
}
