import { compare, emails, finish, hide, login, servers, step } from '../check/compare.ts'

const calls: Record<string, object[]> = {}
const listener = Bun.serve({
  async fetch(request) {
    const { pathname } = new URL(request.url)
    const { at, ...body } = await request.json()
    const signature = request.headers.get('x-signature')?.length
    const type = request.headers.get('content-type')
    ;(calls[pathname] ??= []).push({ ...body, hasTime: Boolean(Date.parse(at)), signature, type })
    return new Response('', { status: body.event === 'booking.updated' ? 500 : 200 })
  },
  port: 4103,
})

hide('url', (url) => (typeof url === 'string' ? url.replace(/(:4103).*/, '$1') : url))
hide('code', (code) => (typeof code === 'string' ? code.length > 4 && /^[A-Z0-9]+$/.test(code) : code))

const admin = { email: 'admin@rooms.test', name: 'Ada', password: 'test1234', roles: ['admin'] }
await step('rooms without login', { path: '/rooms' })
await step('bookings without login', { path: '/bookings' })
await step('settings without login', { path: '/globals/settings' })
await step('first register', { body: admin, method: 'POST', path: '/users/first-register' })
await login('admin', admin.email)
for (const [name, data] of Object.entries({ uma: { name: 'Uma', roles: ['user'] }, ben: { blocked: true } })) {
  const body = { email: `${name}@rooms.test`, password: 'test1234', ...data }
  await step(`create ${name}`, { as: 'admin', body, method: 'POST', path: '/users' })
  await login(name, body.email)
}
await step('users', { as: 'uma', path: '/users?sort=id' })
await step('forgot password', { body: { email: 'uma@rooms.test' }, method: 'POST', path: '/users/forgot-password' })
await step('forgot password without a name', {
  body: { email: 'ben@rooms.test' },
  method: 'POST',
  path: '/users/forgot-password',
})

const map = { type: 'custom', url: 'https://example.com/map' }
const rooms = [
  { close: '10:30', map, name: 'Saal' },
  { map: { url: 'https://example.com' }, name: 'Zimmer', open: '09:15' },
  { map: { type: 'custom', url: 'nowhere' }, name: 'Wrong' },
  { map: { type: 'custom' }, name: 'Empty' },
  { map },
]
for (const room of rooms) {
  await step(`room ${room.name}`, { as: 'admin', body: room, method: 'POST', path: '/rooms' })
}
await step('english room', { as: 'admin', body: { name: 'Hall' }, method: 'PATCH', path: '/rooms/1?locale=en' })
await step('settings', {
  as: 'admin',
  body: (url: string) => {
    const hook = { events: ['booking.created', 'booking.updated'], secret: 'secret', url: `http://localhost:4103/${url.at(-1)}/` }
    return { link: { ...map, appearance: 'outline', label: 'Map' }, webhooks: [hook, { ...hook, enabled: false }, { ...hook, events: ['booking.updated'] }] }
  },
  method: 'POST',
  path: '/globals/settings',
})
await step('settings as user', { as: 'uma', body: { link: map }, method: 'POST', path: '/globals/settings' })

const bookings: [string, string, object][] = [
  ['monday', 'uma', { guests: 2, room: 1, start: '2099-03-02T08:30:00.000Z' }],
  ['same time', 'uma', { room: 1, start: '2099-03-02T08:45:00.000Z' }],
  ['same time in another room', 'uma', { room: 2, start: '2099-03-02T08:45:00.000Z' }],
  ['long', 'uma', { guests: 9, kind: 'long', room: 1, start: '2099-03-02T09:00:00.000Z' }],
  ['too many guests', 'uma', { guests: 5, room: 1, start: '2099-03-03T09:00:00.000Z' }],
  ['saturday', 'uma', { room: 1, start: '2099-03-07T09:00:00.000Z' }],
  ['wrong date', 'uma', { room: 1, start: 'soon' }],
  ['wrong room', 'uma', { room: 99, start: '2099-03-03T09:00:00.000Z' }],
  ['past', 'uma', { room: 1, start: '2020-01-06T09:00:00.000Z' }],
  ['fourth', 'uma', { room: 1, start: '2099-03-04T09:00:00.000Z' }],
  ['fifth', 'uma', { room: 1, start: '2099-03-05T09:00:00.000Z' }],
  ['sixth', 'uma', { room: 1, start: '2099-03-06T09:00:00.000Z' }],
  ['for another', 'admin', { room: 2, start: '2099-03-03T09:00:00.000Z', user: 2 }],
  ['without login', '', { room: 2, start: '2099-03-03T10:00:00.000Z' }],
]
for (const [name, as, body] of bookings) {
  await step(`booking ${name}`, { as, body, method: 'POST', path: '/bookings' })
}
await step('bookings of uma', { as: 'uma', path: '/bookings?sort=start&limit=20' })
await step('bookings as admin', { as: 'admin', path: '/bookings?sort=-start&limit=20&depth=0' })
await step('room with bookings', { as: 'admin', path: '/rooms/1' })
await step('move', { as: 'uma', body: { start: '2099-03-02T12:00:00.000Z' }, method: 'PATCH', path: '/bookings/1' })
await step('move onto another', { as: 'uma', body: { start: '2099-03-02T09:30:00.000Z' }, method: 'PATCH', path: '/bookings/1' })
await step('change guests', { as: 'uma', body: { guests: 3 }, method: 'PATCH', path: '/bookings/1' })
for (const path of ['1/free?day=2099-03-02', '2/free?day=2099-03-02', '2/free?day=2099-03-02&locale=en']) {
  await step(path, { path: `/rooms/${path}` })
}
for (const path of ['1/free', '1/free?day=2.3.2099', '1/free?day=2099-99-99', '99/free?day=2099-03-02', 'x/free']) {
  await step(path, { path: `/rooms/${path}` })
}
await step('export', { as: 'admin', path: '/rooms/export' })
await step('export as user', { as: 'uma', path: '/rooms/export' })
for (const id of [1, 4, 99]) {
  await step(`comment on ${id}`, { as: 'uma', body: { booking: id, text: 'Hello' }, method: 'POST', path: '/comments' })
}
const photo = (name: string, data: object, text = 'text') => ({
  as: 'uma',
  form: () => {
    const form = new FormData()
    form.append('file', new File([text], name, { type: 'text/plain' }))
    form.append('_payload', JSON.stringify(data))
    return form
  },
  method: 'POST',
  path: '/photos',
})
await step('photo', photo('My Photo (1).TXT', { hidden: false }))
await step('same photo', photo('my photo 1.TXT', { alt: 'Again' }))
await step('note', photo('other.txt', { alt: 'A note', note: 'hello' }))
await step('note without a file', { as: 'uma', body: { note: 'alone' }, method: 'POST', path: '/photos' })
await step('photo without a file', { as: 'uma', body: { alt: 'nothing' }, method: 'POST', path: '/photos' })
await step('hidden photo', photo('hidden.txt', { hidden: true }))
await step('photos', { as: 'uma', path: '/photos?sort=id' })
await step('a photo', { as: 'uma', path: '/photos/1' })
await step('file of a photo', { as: 'uma', path: '/photos/file/my-photo-1-.TXT' })
await step('new file', { ...photo('Neues Bild.txt', { alt: '' }, 'longer'), method: 'PATCH', path: '/photos/1' })
await step('change many photos', { as: 'uma', body: { alt: 'all' }, method: 'PATCH', path: '/photos?where[id][less_than]=3' })
await step('photos again', { as: 'uma', path: '/photos?sort=-id' })
await step('login with a prefix', {
  body: { email: 'mailto:uma@rooms.test', password: 'test1234' },
  method: 'POST',
  path: '/users/login',
})
await step('login of spam', { body: { email: 'a@spam.test', password: 'x' }, method: 'POST', path: '/users/login' })
const wish = { email: 'uma@rooms.test', message: '  A room with a view  ', name: ' Uma ', topic: 'rooms' }
const stay = { from: '2099-03-02', guests: 2, to: '2099-03-05T10:00:00+02:00' }
const requests: [string, unknown[]][] = [
  ['request', [wish, { ...wish, phone: '' }, { ...wish, phone: 'x', topic: 'food' }, { email: 1, name: ' ' }, {}, [], 'text']],
  ['stay', [stay, { ...stay, guests: '3', notes: null }, { ...stay, guests: 9 }, { ...stay, to: '2099-06-01' }]],
  ['stay', [{ ...stay, to: '2099-03-01' }, { ...stay, from: 'soon', guests: 0 }, { ...stay, notes: 'x'.repeat(21) }, null]],
  ['code', [{ code: 'abcd', repeat: 'abcd' }, { code: '1234', repeat: '12' }, { code: 'a' }, null]],
  ['menu', [{ label: 'a' }, { items: [{ items: [{ label: 'c' }], label: 'b' }], label: 'a' }, { items: [{ items: [{ label: '' }] }] }]],
  ['menu', [{ items: [{ label: 'a' }, { label: 'b' }, { label: 'c' }], label: 'd' }, 3]],
]
for (const [path, bodies] of requests) {
  for (const body of bodies) {
    await step(`${path} ${JSON.stringify(body)}`, { body: () => body, method: 'POST', path: `/${path}` })
  }
}
for (const query of ['', '?q=a&limit=1&page=2&sort=-name', '?sort=name', '?limit=0&page=x', '?limit=2.5', '?q=a&q=Saal']) {
  await step(`find ${query}`, { path: `/find${query}` })
}
const guarded: [string, Record<string, string>?][] = [
  ['plain'],
  ['key'],
  ['key', { 'x-key': 'wrong' }],
  ['count?max=1'],
  ['count?max=100'],
  ['any'],
  ['any', { 'x-key': 'wrong' }],
  ['any', { 'x-origin': 'https://example.org' }],
  ['user'],
  ['admin'],
  ['admin', { 'x-origin': 'https://example.org' }],
  ['rooms/1'],
  ['rooms/99'],
  ['rooms/x'],
  ['name'],
  ['name', { 'x-name': 'Ada Lovelace' }],
  ['sizes?values=a,bcd'],
  ['sizes?values=a,x,'],
  ['sizes'],
  ['headers'],
  ['headers?text=1'],
  ['redirect'],
  ['redirect?to=/a'],
  ['chosen'],
  ['chosen?second=1'],
  ['work'],
]
for (const [path, headers] of guarded) {
  for (const as of ['admin', 'uma', '']) {
    await step(`guarded ${path} as ${as} ${JSON.stringify(headers)}`, { as, headers, path: `/guarded/${path}` })
  }
}
for (const body of [{ title: ' a ' }, { title: 1 }, { title: 'throw' }, 'text']) {
  await step(`guarded title ${JSON.stringify(body)}`, { body: () => body, method: 'POST', path: '/guarded/title' })
}
await step('guarded title without a body', { method: 'POST', path: '/guarded/title' })
await step('delete', { as: 'uma', method: 'DELETE', path: '/bookings/1' })
await step('delete the past', { as: 'uma', method: 'DELETE', path: '/bookings/4' })
await step('delete many', { as: 'admin', method: 'DELETE', path: '/bookings?where[room][equals]=2' })
await step('comments', { as: 'uma', path: '/comments' })
await step('settings again', { as: 'admin', path: '/globals/settings' })
await step('users again', { as: 'admin', path: '/users?sort=id' })
await Bun.sleep(500)
compare('webhooks', servers.map(({ url }) => calls[`/${url.at(-1)}`] ?? []))
emails()
await listener.stop()
finish()
