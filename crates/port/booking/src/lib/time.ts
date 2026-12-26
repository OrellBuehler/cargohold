export enum Weekday {
  Sunday,
  Monday,
  Tuesday,
  Wednesday,
  Thursday,
  Friday,
  Saturday,
}

export const WEEKDAY_NAMES = [
  'Sunday',
  'Monday',
  'Tuesday',
  'Wednesday',
  'Thursday',
  'Friday',
  'Saturday',
]

export const MINUTE = 60 * 1000
export const HOUR = 60 * MINUTE
export const DAY = 24 * HOUR

export function addMinutes(date: Date | string, minutes: number): Date {
  return new Date(new Date(date).getTime() + minutes * MINUTE)
}

export function startOfDay(date: Date): Date {
  const copy = new Date(date)
  copy.setHours(0, 0, 0, 0)
  return copy
}

export const isWeekend = (date: Date) => [Weekday.Saturday, Weekday.Sunday].includes(date.getDay())

export function overlaps(a: { start: string; end: string }, b: { start: string; end: string }) {
  return new Date(a.start) < new Date(b.end) && new Date(b.start) < new Date(a.end)
}

export const parseTime = (time: string): [number, number] => {
  const [hours, minutes] = time.split(':').map(Number)
  return [hours, minutes]
}

export function slotsOf(date: Date, open: string, close: string, length = 30): string[] {
  const slots: string[] = []
  const [openHours, openMinutes] = parseTime(open)
  const [closeHours, closeMinutes] = parseTime(close)
  const current = startOfDay(date)
  current.setHours(openHours, openMinutes)
  const end = startOfDay(date)
  end.setHours(closeHours, closeMinutes)
  while (current < end) {
    slots.push(current.toISOString())
    current.setMinutes(current.getMinutes() + length)
  }
  return slots
}
