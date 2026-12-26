import type { CollectionBeforeChangeHook } from 'payload'

import order, { MAX_ROWS, Size, colors, isColor, rows } from './constants'

const states = ['a', 'b']
const labels = { a: 'First', b: 'Second', deep: { list: [1, 2] }, none: null }

const allow =
  (allowed: Record<string, boolean>): CollectionBeforeChangeHook =>
  ({ data }) => {
    data.allowed = data.items.map((item) => allowed[item.name] ?? 'unknown')
    return data
  }

export const shared: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.isKnown = states.includes(data.items[0].name)
    data.places = data.items.map((item) => states.indexOf(item.name))
    data.upper = states.map((state) => state.toUpperCase())
    data.all = [...states, 'c']
    for (const state of states) data[state] = 1
    if (!states.some((state) => state === data.name)) data.state = states[0]
    return data
  },
  ({ data }) => {
    const { a, none } = labels
    data.labels = data.items.map((item) => labels[item.name] ?? 'none')
    data.first = a
    data.none = none
    data.copy = { ...labels, c: 1 }
    data.keys = Object.keys(labels)
    data.pairs = Object.entries(labels.deep).map(([key, value]) => `${key}: ${value}`)
    data.second = labels.deep.list[1]
    return data
  },
  ({ data }) => {
    data.colors = data.items.map(({ name }) => colors[name]?.hex)
    data.names = colors.a.names.join(', ')
    data.areColors = data.items.every((item) => isColor(item.name))
    data.sizes = Object.values(Size).filter((size) => size !== data.items[0].name)
    data.isLarge = data.items[0].name === Size.Large
    return data
  },
  ({ data }) => {
    data.items.sort((a, b) => (order[a.name] ?? 9) - (order[b.name] ?? 9))
    data.row = rows.find(({ id }) => id === data.items[0].id)?.label
    data.rows = rows.slice(0, MAX_ROWS)
    data.count = rows.length
    return data
  },
  allow({ a: true, b: false }),
  allow({ a: false, é: true }),
]
