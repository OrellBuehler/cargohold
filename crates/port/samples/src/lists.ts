import type { CollectionBeforeChangeHook } from 'payload'

type Column<T> = { key: keyof T & string; title: string; format?: (value: unknown) => string }

const MONEY = (value: unknown) => `CHF ${Number(value).toFixed(2)}`

const escape = (value: unknown): string => {
  if (value === null || value === undefined) return ''
  const text = value instanceof Date ? value.toISOString() : String(value)
  return /[",\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text
}

function toCSV<T extends Record<string, unknown>>(rows: T[], columns: Column<T>[]): string {
  const header = columns.map(({ title }) => escape(title)).join(',')
  const lines = rows.map((row) =>
    columns.map(({ key, format }) => escape(format ? format(row[key]) : row[key])).join(','),
  )
  return [header, ...lines].join('\n')
}

const COLUMNS: Column<any>[] = [
  { key: 'name', title: 'Name' },
  { key: 'price', title: 'Price', format: MONEY },
]

const trimmed = (text: string) => text.trim()
const lowered = (text: string) => text.toLowerCase()
const dashed = (text: string) => text.replace(/\s+/g, '-')
const CLEANERS = [trimmed, lowered, dashed]

const slugOf = (text: string) => CLEANERS.reduce((value, clean) => clean(value), text)

const RULES = [
  { code: 'empty', message: 'No items', fails: (data) => !data.items.length },
  { code: 'nameless', message: 'No name', fails: (data) => !data.name },
  {
    code: 'expensive',
    message: 'Too expensive',
    fails: (data) => data.items.some((item) => item.price > 10),
    isWarning: true,
  },
]

const problemsOf = (data) => {
  const problems: string[] = []
  for (const { code, fails, isWarning } of RULES) {
    if (!fails(data)) continue
    problems.push(isWarning ? `warning: ${code}` : code)
  }
  return problems
}

const totals = {
  count: (items) => items.length,
  quantity: (items) => items.reduce((sum, item) => sum + (item.quantity ?? 0), 0),
}

const applied = (data, { before, after }: { before: (data) => void; after?: (data) => void }) => {
  before(data)
  data.isApplied = true
  after?.(data)
}

export const lists: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    data.csv = toCSV(data.items, [
      { key: 'id', title: 'ID' },
      { key: 'name', title: 'Name, first', format: (value) => String(value).toUpperCase() },
      { key: 'price', title: 'Price', format: MONEY },
      { key: 'note', title: 'Note' },
    ])
    return data
  },
  ({ data }) => {
    data.csv = toCSV(data.items, COLUMNS)
    return data
  },
  ({ data }) => {
    data.csv = toCSV(data.items, [...COLUMNS, { key: 'quantity', title: 'Quantity' }])
    return data
  },
  ({ data }) => {
    data.slug = slugOf(`  ${data.name} And More `)
    data.other = [trimmed, lowered].reduce((value, clean) => clean(value), ' A b ')
    return data
  },
  ({ data }) => {
    data.problems = problemsOf(data)
    data.isBad = RULES.some(({ fails }) => fails(data))
    data.isFine = RULES.every((rule) => rule.isWarning || !rule.fails(data))
    return data
  },
  ({ data }) => {
    const steps = [
      (value: number) => value + 1,
      (value: number) => value * 2,
      (value: number) => value - data.items.length,
    ]
    let result = data.items.length
    for (const step of steps) result = step(result)
    data.result = result
    return data
  },
  ({ data }) => {
    RULES.forEach((rule, index) => {
      if (rule.isWarning) return
      data[rule.code] = `${index}: ${rule.message}`
    })
    return data
  },
  ({ data }) => {
    data.count = totals.count(data.items)
    data.quantity = totals.quantity(data.items)
    return data
  },
  ({ data }) => {
    applied(data, {
      before: (own) => {
        own.name = own.name?.trim()
      },
    })
    applied(data, {
      before: (own) => {
        own.first = own.items[0].name
      },
      after(own) {
        own.last = own.items.at(-1).name
      },
    })
    return data
  },
  ({ data }) => {
    const { label, render } = { label: 'Items', render: (value) => `<b>${value}</b>` }
    data.html = render(`${label}: ${data.items.length}`)
    return data
  },
]
