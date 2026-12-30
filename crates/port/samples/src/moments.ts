import type { CollectionBeforeChangeHook } from 'payload'

const LIMIT = new Date('2024-02-15T00:00:00Z')

const momentOf = (value?: string | null): Date | null => (value ? new Date(value) : null)

const isLate = (date: Date | undefined, limit: Date) => date !== undefined && date > limit

const latest = (values: string[]) => {
  let last: Date | null = null
  for (const value of values) {
    const date = new Date(value)
    if (!last || date > last) last = date
  }
  return last
}

const span = (from: Date, to?: Date | null) => {
  if (!to) return 'open'
  const days = Math.round((to.getTime() - from.getTime()) / 86400000)
  return `${days} days`
}

const daysOf = (items: { id: number | string; names?: string[] }[]) =>
  items.map((item) => `2024-0${Number(item.id) + 1}-1${item.names?.length ?? 5}`)

export const moments: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const start = data.name ? new Date(data.start) : null
    const end = data.vat ? new Date('2026-04-10') : undefined
    data.start = start
    data.end = end
    data.hasEnd = end !== undefined
    data.isEarly = start !== null && start < LIMIT
    data.isLate = end ? end >= LIMIT : false
    data.isOpen = start && (!end || end > start) ? 'open' : 'closed'
    return data
  },
  ({ data }) => {
    const start = data.name ? new Date(data.start) : null
    return {
      ...data,
      time: start?.getTime() ?? 0,
      iso: start ? start.toISOString() : null,
      chained: start?.toISOString(),
      year: start?.getUTCFullYear(),
      day: start?.toISOString().slice(0, 10) ?? 'none',
      safe: (start ?? LIMIT).getTime(),
      other: (start || LIMIT).toISOString(),
    }
  },
  ({ data }) => {
    const times = daysOf(data.items).map((day: string) => new Date(day)).map((date: Date) => date.getTime())
    const dates: Date[] = daysOf(data.items).map((day: string) => new Date(day))
    dates.sort((one, two) => two.getTime() - one.getTime())
    const [first] = dates
    return {
      ...data,
      times,
      dates,
      first: first?.getUTCDate(),
      months: dates.map((date) => date.getUTCMonth() + 1),
      isos: dates.filter((date) => date.getTime() > LIMIT.getTime()).map((date) => date.toISOString()),
    }
  },
  ({ data }) => {
    const start = momentOf(data.name && data.start)
    const end = momentOf(data.vat ? '2026-04-10' : null)
    if (!start) return { ...data, span: null }
    return { ...data, span: span(start, end), late: isLate(end ?? undefined, LIMIT), start }
  },
  ({ data }) => {
    const last = latest(daysOf(data.items))
    if (!last) throw new Error('No days')
    data.last = last.toISOString()
    data.next = new Date(last.getTime() + 86400000)
    return data
  },
  ({ data }) => {
    let next: Date | undefined
    if (data.name) next = new Date(data.start)
    if (data.tags.length && !next) next = new Date(daysOf(data.items)[0])
    if (next && next < LIMIT) next = undefined
    data.next = next
    data.month = next?.getUTCMonth()
    return data
  },
  ({ data }) => {
    const plan = { at: data.name ? new Date(data.start) : new Date(0), until: data.vat && new Date('2026-04-10') }
    data.at = plan.at.getTime()
    data.until = plan.until ? plan.until.toISOString() : 'never'
    return data
  },
]
