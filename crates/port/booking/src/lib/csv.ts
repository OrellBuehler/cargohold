type Column<T> = { key: keyof T & string; title: string; format?: (value: unknown) => string }

const escape = (value: unknown): string => {
  if (value === null || value === undefined) return ''
  const text = value instanceof Date ? value.toISOString() : String(value)
  return /[",\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text
}

export function toCSV<T extends Record<string, unknown>>(rows: T[], columns: Column<T>[]): string {
  const header = columns.map(({ title }) => escape(title)).join(',')
  const lines = rows.map((row) =>
    columns.map(({ key, format }) => escape(format ? format(row[key]) : row[key])).join(','),
  )
  return [header, ...lines].join('\n')
}
