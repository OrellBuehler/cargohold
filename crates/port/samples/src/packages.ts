import {
  add,
  addDays,
  addMonths,
  compareDesc,
  differenceInCalendarDays,
  differenceInHours,
  endOfMonth,
  format,
  formatISO,
  isAfter,
  isBefore,
  isSameMonth,
  isValid,
  isWeekend,
  isWithinInterval,
  max,
  parseISO,
  startOfWeek,
  subHours,
} from 'date-fns'
import { de } from 'date-fns/locale/de'
import { enUS } from 'date-fns/locale/en-US'
import { fr } from 'date-fns/locale/fr'
import escapeHtml from 'escape-html'
import _ from 'lodash'
import isEqual from 'lodash/isEqual'
import type { CollectionBeforeChangeHook } from 'payload'

const day = (date) => format(new Date(date), 'dd.MM.yyyy')

export const packages: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const start = parseISO(data.start)
    const end = addMonths(start, 1)
    data.isLater = isAfter(end, start) && !isBefore(end, start)
    data.days = differenceInCalendarDays(end, start)
    data.hours = differenceInHours(new Date(data.start), subHours(start, 5))
    data.label = `${format(start, 'dd.MM.yyyy HH:mm')} - ${format(end, 'PPP')}`
    data.end = end.toISOString()
    return data
  },
  ({ data }) => {
    if (!isValid(new Date(data.start)) || !isValid(new Date(data.name))) {
      data.reason = 'Not a date'
      return data
    }
    data.isWeekend = isWeekend(data.start)
    return data
  },
  ({ data }) => {
    data.month = format(data.start, 'd. MMMM yyyy', { locale: de })
    data.weekday = format(data.start, 'EEEE', { locale: data.name ? de : enUS })
    data.french = format(data.start, 'PPPP', { locale: fr })
    data.week = formatISO(startOfWeek(data.start, { locale: de }), { representation: 'date' })
    data.monday = formatISO(startOfWeek(data.start, { weekStartsOn: 1 }))
    return data
  },
  ({ data }) => {
    const last = max([new Date(data.start), new Date('2026-02-01')])
    data.last = add(last, { days: 1, hours: data.items.length }).toISOString()
    data.isInside = isWithinInterval(new Date(data.start), {
      start: new Date('2026-01-01'),
      end: endOfMonth(new Date('2026-01-01')),
    })
    data.isSameMonth = isSameMonth(last, new Date(data.start))
    return data
  },
  ({ data }) => {
    data.dates = data.items.map((item, index) => format(addDays(new Date(data.start), index), 'P'))
    data.labels = [data.start, '2026-05-01'].map(day)
    data.sorted = [data.start, '2026-05-01', '2025-05-01'].sort((a, b) =>
      compareDesc(new Date(a), new Date(b)),
    )
    return data
  },
  ({ data }) => {
    data.lines = data.lines?.map((line) => format(new Date(line.date), 'yyyy'))
    return data
  },
  ({ data }) => {
    data.html = `<p>${escapeHtml(`${data.name} & "more"`)}</p>`
    data.slug = _.kebabCase(data.name)
    data.title = _.startCase(`${data.name} is-a name`)
    data.short = _.truncate(`${data.name}, which is a long name`, { length: 12 })
    data.words = _.words(data.name).length
    return data
  },
  ({ data }) => {
    data.unique = _.uniqBy(data.items, 'id')
    data.groups = _.groupBy(data.items, (item) => item.name)
    data.byId = _.keyBy(data.items, 'id')
    data.total = _.sumBy(data.items, 'price')
    data.order = _.orderBy(data.items, ['name', 'price'], ['desc', 'asc'])
    data.cheap = _.sortBy(data.items, ['price'])
    data.pairs = _.chunk(data.tags, 2)
    return data
  },
  ({ data }) => {
    data.first = _.get(data, 'items[0].names[0]', 'none')
    data.text = _.get(data, 'content.root.children.0.text', 'none')
    data.missing = _.get(data, ['a', 'b'], null)
    data.isEmpty = _.isEmpty(data.tags) || _.isEmpty(data.lines)
    data.plain = _.omit(_.pick(data, ['name', 'vat', 'password']), ['password'])
    return data
  },
  ({ data }) => {
    const copy = _.cloneDeep(data.items[0])
    copy.price = 3
    data.isSame = isEqual(copy, data.items[0])
    data.isNamed = _.isString(data.name) && !_.isNil(data.vat)
    data.items = _.compact(data.items.map((item) => item.quantity))
    return data
  },
]
