import type { Endpoint, PayloadHandler } from 'payload'
import { convertLexicalToPlaintext } from '@payloadcms/richtext-lexical/plaintext'
import { groupBy, unique } from '../lib/list'
import { escapeXml, tag } from '../lib/xml'

const site = process.env.SITE_URL || 'https://club.example.com'

export const feed: PayloadHandler = async (req) => {
  const { docs } = await req.payload.find({
    collection: 'news',
    limit: 20,
    overrideAccess: false,
    sort: '-publishedAt',
    where: { _status: { equals: 'published' } },
  })
  const items = docs.map((post) =>
    [
      '<item>',
      tag('title', post.title),
      tag('link', `${site}/news/${post.slug}`),
      tag('description', convertLexicalToPlaintext({ data: post.content }).slice(0, 300)),
      tag('pubDate', new Date(post.publishedAt ?? post.createdAt).toUTCString()),
      `<guid isPermaLink="false">${post.id}</guid>`,
      '</item>',
    ].join(''),
  )
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><title>${escapeXml('News & more')}</title><link>${site}</link>${items.join('')}</channel></rss>`
  return new Response(xml, {
    headers: {
      'Cache-Control': 'public, max-age=300, stale-while-revalidate=3600',
      'Content-Type': 'application/rss+xml; charset=utf-8',
    },
  })
}

const icsDate = (date: string) => new Date(date).toISOString().replace(/[-:]|\.\d{3}/g, '')

export const calendar: Endpoint = {
  handler: async (req) => {
    const token = req.searchParams.get('token')
    const { docs: owners } = await req.payload.find({
      collection: 'users',
      limit: 1,
      where: { calendarToken: { equals: token } },
      overrideAccess: true,
    })
    if (!token || !owners[0]) return new Response('Not found', { status: 404 })
    const teams = (owners[0].teams ?? []).map((team) => (typeof team === 'object' ? team.id : team))
    const { docs: events } = await req.payload.find({
      collection: 'events',
      depth: 1,
      pagination: false,
      sort: 'start',
      where: {
        and: [
          { start: { greater_than: new Date(Date.now() - 30 * 86_400_000).toISOString() } },
          { or: [{ team: { exists: false } }, { team: { in: teams } }] },
        ],
      },
      overrideAccess: true,
    })
    const lines = events.flatMap((event) => [
      'BEGIN:VEVENT',
      `UID:${event.id}@club`,
      `DTSTAMP:${icsDate(event.updatedAt)}`,
      `DTSTART:${icsDate(event.start)}`,
      `DTEND:${icsDate(event.end ?? event.start)}`,
      `SUMMARY:${event.title.replace(/([,;\\])/g, '\\$1')}`,
      ...(event.place ? [`LOCATION:${event.place}`] : []),
      'END:VEVENT',
    ])
    const text = ['BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:-//club//EN', ...lines, 'END:VCALENDAR']
    return new Response(text.join('\r\n'), {
      headers: {
        'Content-Disposition': 'inline; filename="club.ics"',
        'Content-Type': 'text/calendar',
      },
    })
  },
  method: 'get',
  path: '/calendar.ics',
}

export const program: Endpoint = {
  handler: async (req) => {
    const month = String(req.query.month ?? new Date().toISOString().slice(0, 7))
    if (!/^\d{4}-\d{2}$/.test(month)) {
      return Response.json({ error: 'Use YYYY-MM.' }, { status: 400 })
    }
    const start = new Date(`${month}-01T00:00:00.000Z`)
    const end = new Date(start)
    end.setUTCMonth(end.getUTCMonth() + 1)
    const { docs } = await req.payload.find({
      collection: 'events',
      limit: 500,
      locale: req.locale,
      overrideAccess: false,
      req,
      sort: 'start',
      where: { start: { greater_than_equal: start.toISOString(), less_than: end.toISOString() } },
    })
    const days = groupBy(docs, (event) => event.start.slice(0, 10))
    return Response.json({
      days: Object.entries(days)
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([day, events]) => ({
          day,
          events: events.map(({ id, start, title }) => ({ id, start, title })),
          full: events.every((event) => (event.guests?.length ?? 0) >= (event.places ?? Infinity)),
        })),
      places: unique(docs.map((event) => event.place).filter(Boolean)).sort(),
      total: docs.length,
    })
  },
  method: 'get',
  path: '/program',
}
