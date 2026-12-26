import type { CollectionBeforeChangeHook } from 'payload'

const collator = new Intl.Collator('de', { numeric: true, sensitivity: 'base' })

const names = [
  'z',
  'Zürich',
  'zurich',
  'Ärger',
  'a',
  'B',
  'ß',
  'ss',
  '10',
  '9',
  '-x',
  '_y',
  'ø',
  'o',
]
const words = ['co-op', 'coop', 'CO-OP', 'co op', "co'op", 'Co', 'cö', '', ' a', 'a b', 'ab', 'a-b']
const signs = [
  '東京',
  'Ж',
  'а',
  'α',
  '1st',
  '½',
  '€5',
  '$5',
  '#1',
  '@me',
  '😀',
  'e\u0301',
  'é',
  'Å',
  'æ',
]

export const order: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.tags.sort((a, b) => a.localeCompare(b))
    data.items.sort((a, b) => a.name.localeCompare(b.name) || b.price - a.price)
    return data
  },
  ({ data }) => {
    data.tags = [...data.tags].sort(collator.compare)
    data.order = collator.compare(data.name, 'O 2')
    return data
  },
  ({ data }) => {
    data.tags = data.tags.toSorted((a, b) =>
      b.localeCompare(a, data.locale ?? 'de', { numeric: true }),
    )
    data.isLast = data.name.localeCompare('m', undefined, { sensitivity: 'accent' }) > 0
    return data
  },
  () => {
    const all = [...names, ...words, ...signs]
    return {
      cases: [...all].sort(new Intl.Collator('fr', { sensitivity: 'case' }).compare),
      danish: [...all].sort(new Intl.Collator('da').compare),
      plain: [...all].sort((a, b) => a.localeCompare(b)),
      swedish: [...all].sort(new Intl.Collator('sv').compare),
    }
  },
]
