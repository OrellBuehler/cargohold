import { formatRelativeDate, getRelativeTimeFormat } from '@payloadcms/ui/utilities/formatRelativeDate'

type Item = { dateLabel?: string; dateTime?: string }

export const withDateLabels = <T extends { items?: Item[] }>(page: T, language: string): T => {
  const relativeTimeFormat = getRelativeTimeFormat(language)
  return {
    ...page,
    items: (page.items ?? []).map((item) =>
      item.dateTime && !item.dateLabel
        ? { ...item, dateLabel: formatRelativeDate({ relativeTimeFormat, value: item.dateTime }) }
        : item,
    ),
  }
}
