import { expect, test } from 'bun:test'

import { withDateLabels } from './dates.ts'

test('adds missing labels in the language of the user', () => {
  const dateTime = new Date(Date.now() - 2 * 24 * 60 * 60 * 1000).toISOString()
  expect(withDateLabels({ items: [{ dateTime }, { dateLabel: 'x', dateTime }, {}] }, 'de').items).toEqual([
    { dateLabel: 'vorgestern', dateTime },
    { dateLabel: 'x', dateTime },
    {},
  ])
  expect(withDateLabels({}, 'en')).toEqual({ items: [] })
})
