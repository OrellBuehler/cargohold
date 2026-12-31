import { createHash } from 'node:crypto'
import { emails, finish, hide, login, run, step, table } from '../check/compare.ts'

hide('detail', (detail) => String(detail).replace(/ \d{4}-[^,)]+/g, ' at'))
hide('changes', (changes) =>
  Array.isArray(changes) ? changes.filter(({ field, to }) => field !== 'address' || to) : changes,
)
hide('retries', (retries) => (typeof retries === 'number' ? { attempts: retries } : retries))

await step('teams without login', { path: '/teams' })
await step('users without login', { path: '/users' })
await step('events without login', { path: '/events' })
await step('init', { path: '/users/init' })
const memberUntil = '2099-01-01T00:00:00.000Z'
await step('first register', {
  body: {
    email: 'Admin@Club.test ',
    firstName: 'Ada',
    lastName: 'Admin',
    memberUntil,
    password: 'test1234',
    rank: 'admin',
  },
  method: 'POST',
  path: '/users/first-register',
})
await login('admin', 'admin@club.test')
await login('nobody', 'admin@club.test', 'wrong')
await step('me', { as: 'admin', path: '/users/me' })
await step('me without login', { path: '/users/me' })
await step('team', { as: 'admin', body: { name: 'Juniors' }, method: 'POST', path: '/teams' })
await step('second team', { as: 'admin', body: { name: 'Seniors' }, method: 'POST', path: '/teams' })
await step('team without a name', { as: 'admin', body: {}, method: 'POST', path: '/teams' })
const people: [string, object][] = [
  ['coach', { birthday: '1990-12-27T00:00:00.000Z', firstName: 'Carl', language: 'en', lastName: 'Coach', phone: '+41 44 123 45 67', rank: 'coach', teams: [1] }],
  ['member', { birthday: '2000-12-26T00:00:00.000Z', firstName: 'Mia', rank: 'member', teams: [1] }],
  ['guest', { lastName: 'Guest' }],
  ['old', { firstName: 'Olga', memberUntil: '2020-01-01T00:00:00.000Z', otherEmails: [{ email: 'olga@home.test' }] }],
]
for (const [name, data] of people) {
  await step(`create ${name}`, {
    as: 'admin',
    body: { email: `${name}@club.test`, memberUntil, password: 'test1234', ...data },
    headers: { 'x-forwarded-for': '10.0.0.1, 10.0.0.2' },
    method: 'POST',
    path: '/users',
  })
  await login(name, `${name}@club.test`)
}
await step('duplicate email', {
  as: 'admin',
  body: { email: 'coach@club.test', password: 'test1234' },
  method: 'POST',
  path: '/users',
})
await step('other email of a user', {
  as: 'admin',
  body: { email: 'OLGA@home.test', password: 'test1234' },
  method: 'POST',
  path: '/users',
})
await step('invalid phone', {
  as: 'admin',
  body: { email: 'x@club.test', password: 'test1234', phone: 'abc' },
  method: 'POST',
  path: '/users',
})
await step('create as member', {
  as: 'member',
  body: { email: 'x@club.test', password: 'test1234' },
  method: 'POST',
  path: '/users',
})
for (const name of ['admin', 'coach', 'member', 'guest', 'old']) {
  await step(`users as ${name}`, { as: name, path: '/users?sort=id' })
  await step(`access as ${name}`, { as: name, path: '/access' })
}
await step('own phone as member', {
  as: 'member',
  body: { phone: '044 123 45 67', address: { city: 'Bern', street: 'Weg 1' } },
  method: 'PATCH',
  path: '/users/3',
})
await step('own rank as member', { as: 'member', body: { rank: 'admin' }, method: 'PATCH', path: '/users/3' })
await step('rank of another as member', {
  as: 'member',
  body: { rank: 'admin' },
  method: 'PATCH',
  path: '/users/2',
})
await step('audit log as admin', { as: 'admin', path: '/audit-log?sort=id&limit=50' })
await step('audit log as member', { as: 'member', path: '/audit-log' })
await step('write the audit log', { as: 'admin', body: { action: 'x' }, method: 'POST', path: '/audit-log' })
await step('team of coach', {
  as: 'admin',
  body: { coaches: [2], members: [3] },
  method: 'PATCH',
  path: '/teams/1',
})
await step('same team again', {
  as: 'admin',
  body: { coaches: [2], members: [3] },
  method: 'PATCH',
  path: '/teams/1',
})
const events = [
  { end: '2099-03-05T20:00:00.000Z', guests: [2], place: 'Hall; big', places: 2, start: '2099-03-05T18:00:00.000Z', team: 1, title: 'Training, first', visibility: 'team' },
  { place: 'Field', start: '2099-03-06T18:00:00.000Z', title: 'Tournament' },
  { place: 'Field', start: '2099-03-06T08:00:00.000Z', team: 2, title: 'Seniors only', visibility: 'team' },
  { place: 'Bar', places: 1, start: '2099-04-01T08:00:00.000Z', team: 2, title: 'Party' },
]
for (const event of events) {
  await step(`event ${event.title}`, { as: 'admin', body: event, method: 'POST', path: '/events' })
}
await step('event of coach', {
  as: 'coach',
  body: { start: '2099-03-07T18:00:00.000Z', team: 1, title: 'Talk' },
  method: 'POST',
  path: '/events?locale=en',
})
await step('event that ends early', {
  as: 'admin',
  body: { end: '2099-03-05T17:00:00.000Z', start: '2099-03-05T18:00:00.000Z', title: 'Wrong' },
  method: 'POST',
  path: '/events',
})
for (const name of ['admin', 'coach', 'member', 'guest']) {
  await step(`events as ${name}`, { as: name, path: '/events?sort=id&depth=0' })
  await step(`program as ${name}`, { as: name, path: '/events/program?month=2099-03' })
}
await step('program in english', { as: 'admin', path: '/events/program?month=2099-03&locale=en' })
await step('program without login', { path: '/events/program?month=2099-03' })
await step('program with a wrong month', { as: 'admin', path: '/events/program?month=2099' })
await step('program of an invalid month', { as: 'admin', path: '/events/program?month=2099-13' })
await step('program of now', { as: 'admin', path: '/events/program' })
await step('sign-up', { as: 'member', method: 'POST', path: '/events/1/sign-up' })
await step('sign-up again', { as: 'member', method: 'POST', path: '/events/1/sign-up' })
await step('sign-up waiting', { as: 'guest', method: 'POST', path: '/events/1/sign-up' })
await step('sign-up without places', { as: 'guest', method: 'POST', path: '/events/2/sign-up' })
await step('sign-up without login', { method: 'POST', path: '/events/2/sign-up' })
await step('sign-up of a missing event', { as: 'guest', method: 'POST', path: '/events/99/sign-up' })
await step('sign-up of a wrong id', { as: 'guest', method: 'POST', path: '/events/abc/sign-up' })
const text = (value: string, format = 0) => ({ detail: 0, format, mode: 'normal', style: '', text: value, type: 'text', version: 1 })
const block = (type: string, children: object[], more = {}) => ({ children, direction: null, format: '', indent: 0, type, version: 1, ...more })
const content = { root: block('root', [block('heading', [text('Big <news>')], { tag: 'h2' }), block('paragraph', [text('Hello '), text('world', 1)]), block('list', [block('listitem', [text('One')], { value: 1 })], { listType: 'bullet', start: 1, tag: 'ul' })]) }
await step('news', {
  as: 'admin',
  body: { _status: 'published', content, publishedAt: '2026-05-01T10:00:00.000Z', title: 'Grüezi & welcome' },
  method: 'POST',
  path: '/news',
})
await step('older news', {
  as: 'admin',
  body: { _status: 'published', content, publishedAt: '2026-04-01T10:00:00.000Z', title: 'Training camp' },
  method: 'POST',
  path: '/news',
})
await step('draft', { as: 'admin', body: { title: 'Secret' }, method: 'POST', path: '/news?draft=true' })
await step('change news', {
  as: 'admin',
  body: { title: 'English' },
  method: 'PATCH',
  path: '/news/1?locale=en',
})
await step('autosave', {
  as: 'admin',
  body: { title: 'Autosaved' },
  method: 'PATCH',
  path: '/news/3?draft=true&autosave=true',
})
await step('news without login', { path: '/news?sort=id' })
await step('news as admin', { as: 'admin', path: '/news?sort=id&draft=true&locale=all' })
await step('versions', { as: 'admin', path: '/news/versions?sort=id' })
await step('feed', { path: '/feed.xml' })
await step('feed with login', { as: 'admin', path: '/feed.xml?locale=en' })
for (const q of ['', '?q=t', '?q=tr', '?q=Fi&limit=1', '?q=field&limit=0', '?q=juni', '?q=%20Training%20&limit=99', '?q=camp&limit=x', '?q=a&q=b', '?q[a]=training']) {
  await step(`search ${q}`, { as: 'admin', path: `/search${q}` })
}
await step('search as guest', { as: 'guest', path: '/search?q=tr' })
await step('search without login', { path: '/search?q=tr' })
const csv = (value: string) => () => {
  const form = new FormData()
  form.set('file', new File([value], 'members.csv', { type: 'text/csv' }))
  form.set('_payload', '{}')
  return form
}
const table1 = '\uFEFFfirstName;lastName;email;birthday\r\nIda;"Import; the first";ida@club.test;1999-01-02\r\nIvo;;ivo@club.test;\r\n;;;\r\nCarla;Coach;coach@club.test;1980-05-06\r\n\r\n'
await step('import', { as: 'admin', form: csv(table1), method: 'POST', path: '/users/import' })
await step('import again', { as: 'admin', form: csv(table1), method: 'POST', path: '/users/import' })
await step('import a wrong address', {
  as: 'admin',
  form: csv('firstName;lastName;email;birthday\nA;B;new@club.test;\nC;D;wrong;\n'),
  method: 'POST',
  path: '/users/import',
})
await step('import other columns', {
  as: 'admin',
  form: csv('a;email\n1;2'),
  method: 'POST',
  path: '/users/import',
})
await step('import without file', { as: 'admin', body: {}, method: 'POST', path: '/users/import' })
await step('import as member', { as: 'member', form: csv(table1), method: 'POST', path: '/users/import' })
await step('import as nobody', { form: csv(table1), method: 'POST', path: '/users/import' })
await table('users', 'select id, number, first_name, last_name, email, rank, birthday, length(calendar_token) from users order by id')
await run("update users set calendar_token = 'calendar' where id = 3")
await step('german title', { as: 'admin', body: { title: 'Vortrag' }, method: 'PATCH', path: '/events/5' })
await step('calendar', { path: '/events/calendar.ics?token=calendar' })
await step('calendar with a wrong token', { path: '/events/calendar.ics?token=x' })
await step('calendar without a token', { path: '/events/calendar.ics' })
await step('ask for a link', { body: { email: 'Member@club.test' }, method: 'POST', path: '/users/link' })
await step('link of a stranger', { body: { email: 'who@club.test' }, method: 'POST', path: '/users/link' })
await step('link without an address', { body: { email: 5 }, method: 'POST', path: '/users/link' })
await step('link without a body', { method: 'POST', path: '/users/link' })
await table('links', 'select id, length(link_hash), link_expires > now() from users where link_hash is not null')
await step('wrong link', { path: '/users/link/abc' })
const hash = createHash('sha256').update('abc').digest('hex')
await run(`update users set link_hash = '${hash}' where id = 3`)
await step('link', { path: '/users/link/abc' }, (_, { sessions }, { headers }) => {
  sessions.linked = /club-token=([^;]+)/.exec(headers['set-cookie'])?.[1]
})
await step('link twice', { path: '/users/link/abc' })
await step('me with a link', { as: 'linked', path: '/users/me' })
await step('oauth', { path: '/users/oauth/start' })
await step('oauth without code', { path: '/users/oauth/callback' })
await step('oauth with a wrong state', { path: '/users/oauth/callback?code=1&state=a.b' })
await step('leave', { as: 'linked', method: 'POST', path: '/users/leave' })
await step('leave again', { as: 'linked', method: 'POST', path: '/users/leave' })
await step('me after leaving', { as: 'linked', path: '/users/me' })
for (const good of [
  { contact: 'a@b.ch', link: 'https://Shop.example:8443/files/Gr%C3%B6sse%20A.PDF?page=2', name: 'ÄPFEL', plain: 'abc', stock: 2 },
  { link: 'not a link', name: 'Birnen', note: ' ab ', stock: 1 },
  { link: 'http://x.ch', name: 'Birnen', note: ' abc ', stock: 1 },
  { name: 'xBirnen' },
  { name: 'a name that is too long' },
  { name: '' },
  { contact: 'nobody', name: 'Kiwi', stock: 13 },
  { name: 'Kiwi', plain: 'too long', stock: -1 },
  { name: 'Kiwi', stock: '4' },
  { link: 'ftp://host/a%20b/.env?pages=1', name: 'Kiwi' },
]) {
  await step(`good ${JSON.stringify(good)}`, { as: 'admin', body: good, method: 'POST', path: '/goods' })
}
for (const [name, body] of Object.entries({
  'goods': { count: 1, from: 1, to: 2 },
  'goods back': { count: 1, from: 2, to: 1 },
  'more goods than there are': { count: 40, from: 1, to: 2 },
  'too many goods': { count: 51, from: 1, to: 2 },
  'goods to nowhere': { count: 1, from: 1, to: 99 },
})) {
  await step(`move ${name}`, { body, method: 'POST', path: '/goods/move' })
}
await step('move several goods', { body: [{ count: 2, from: 1, to: 2 }, { count: 2, from: 2, to: 1 }], method: 'POST', path: '/goods/move-all' })
await step('move several goods with a mistake', { body: [{ count: 1, from: 1, to: 2 }, { count: 9, from: 1, to: 2 }], method: 'POST', path: '/goods/move-all' })
await step('try a move', { path: '/goods/try-move?from=1&to=2' })
await step('try a wrong move', { path: '/goods/try-move?from=99&to=2' })
await step('keys', { path: '/goods/keys?names=good:1,good:2,%C3%A4%F0%9F%98%80&number=12345678901234567' })
await step('keys without a number', { path: '/goods/keys' })
await step('keys with a wrong number', { path: '/goods/keys?number=1.5' })
await step('note goods', { body: { names: ['Kiwi', 'Birnen', 'nothing'] }, method: 'POST', path: '/goods/note-all' })
await Bun.sleep(1500)
await step('notes', { path: '/goods/notes' })
await step('note goods and give up', { body: { fail: true, names: ['Kiwi'] }, method: 'POST', path: '/goods/note-all' })
await Bun.sleep(1500)
await step('notes after giving up', { path: '/goods/notes?clear=1' })
await step('no notes', { path: '/goods/notes' })
for (const body of [{}, { kind: null }, { kind: null, step: 3 }, { kind: null }, { from: '2026-12-31', name: 'Kiwi' }]) {
  await step(`counts ${JSON.stringify(body)}`, { body, method: 'POST', path: '/goods/counts' })
}
await step('raw query', { path: '/goods/raw?ids=2,1&page=3' })
await table('moved goods', 'select id, name, stock from goods order by id')
await step('types of a query', { path: '/orders/types' })
for (const order of [
  { _status: 'published', good: 1, team: 1, title: 'One' },
  { _status: 'published', good: 1, team: 2, title: 'Two' },
  { _status: 'published', good: 1, title: 'Sold out' },
  { _status: 'published', good: 2, title: 'Hidden' },
  { _status: 'published', title: 'Without a good' },
  { good: 2, team: 2, title: 'Draft' },
]) {
  await step(`order ${order.title}`, { as: 'admin', body: order, method: 'POST', path: '/orders' })
}
await step('orders', { path: '/orders?sort=id' })
await step('orders of a team', { headers: { 'x-team': '2' }, path: '/orders?sort=id' })
await step('orders of a team with a filter', { headers: { 'x-team': '2' }, path: '/orders?where[title][equals]=One' })
await step('orders of a team with a wrong filter', { headers: { 'x-team': '2' }, path: '/orders?where[nope][equals]=1' })
await step('order of a team', { headers: { 'x-team': '2' }, path: '/orders/1' })
await step('count of a team', { headers: { 'x-team': '2' }, path: '/orders/count' })
await step('short orders', { headers: { 'x-short': '1' }, path: '/orders?sort=title&limit=5' })
await step('short orders with a filter', { headers: { 'x-short': '1' }, path: '/orders?where[title][equals]=Hidden' })
await step('flat orders', { headers: { 'x-flat': '1' }, path: '/orders?sort=id&depth=2' })
await step('flat order', { headers: { 'x-flat': '1' }, path: '/orders/1?depth=2' })
await step('several reads', { path: '/orders/reads' })
await step('several short reads', { headers: { 'x-short': '1' }, path: '/orders/reads' })
await step('orders by team', { path: '/orders/by-team' })
await step('orders of one team', { path: "/orders/by-team?team=Juniors&limit=1" })
await step('orders by ids', { path: '/orders/by-team?ids=1,2,5' })
await step('orders of a wrong team', { path: "/orders/by-team?team=' OR 1=1 --" })
await step('orders by team with a wrong limit', { path: '/orders/by-team?limit=x' })
await step('rename as a draft', { headers: { 'x-draft': '1' }, method: 'POST', path: '/orders/1/rename' })
await step('rename', { method: 'POST', path: '/orders/2/rename' })
await step('change as a draft', { body: { title: 'Newer' }, headers: { 'x-draft': '1' }, method: 'PATCH', path: '/orders/2' })
await step('change all as drafts', { body: { title: 'All' }, headers: { 'x-draft': '1' }, method: 'PATCH', path: '/orders?where[id][greater_than]=0&sort=id' })
await step('details of a query', { path: '/orders/details?name=Anna' })
await step('details again', { path: "/orders/details?name=O'Neil" })
await step('details once more', { path: "/orders/details?name=O'Neil" })
for (const kind of ['unique', 'empty', 'column', 'type', 'syntax']) {
  await step(`caught error ${kind}`, { path: `/orders/errors?kind=${kind}` })
  await step(`error ${kind}`, { path: `/orders/refused?kind=${kind}` })
}
await step('error of a create', { path: '/orders/refused?kind=create' })
await table('goods', 'select id, name, stock from goods order by id')
await table('orders', 'select id, title, good_id, team_id, number, "left", _status from orders order by id')
await table('numbers', 'select id, key, value from numbers order by id')
await step('delete a used team', { as: 'admin', method: 'DELETE', path: '/teams/1' })
await step('delete another used team', { as: 'admin', method: 'DELETE', path: '/teams/2' })
await step('delete all teams', { as: 'admin', method: 'DELETE', path: '/teams?where[id][exists]=true' })
await step('delete a user as member', { as: 'coach', method: 'DELETE', path: '/users/6' })
await step('delete a user', { as: 'admin', method: 'DELETE', path: '/users/6' })
await step('delete an event', { as: 'admin', method: 'DELETE', path: '/events/4' })
await step('delete a team', { as: 'admin', method: 'DELETE', path: '/teams/2' })
await step('jobs without login', { path: '/payload-jobs/run' })
await step('jobs with a secret', { headers: { authorization: 'Bearer cron' }, path: '/payload-jobs/run' })
await step('preview', { as: 'admin', path: '/news/1/preview' })
await step('unknown path', { path: '/unknown' })
await step('empty notice', { path: '/globals/notice' })
await step('notice', { as: 'admin', body: { _status: 'published', text: 'Open', title: 'Hallo' }, method: 'POST', path: '/globals/notice' })
await step('notice in English', { as: 'admin', body: { _status: 'published', title: 'Hello' }, method: 'POST', path: '/globals/notice?locale=en' })
await step('draft of the notice', { as: 'admin', body: { _status: 'draft', text: 'Closed', title: 'Entwurf' }, method: 'POST', path: '/globals/notice?draft=true' })
await step('notice as a guest', { as: 'guest', method: 'POST', body: { text: 'No' }, path: '/globals/notice' })
for (const as of [undefined, 'guest', 'admin']) {
  await step(`notice for ${as}`, { as, path: '/globals/notice' })
  await step(`draft of the notice for ${as}`, { as, path: '/globals/notice?draft=true' })
  await step(`English draft of the notice for ${as}`, { as, path: '/globals/notice?draft=true&locale=en' })
}
await step('health', { path: '/health' })
await step('fault', { path: '/fault?value=x' })
await step('no fault', { path: '/fault?value=1' })
await step('thrown fault', { path: '/fault?value=x&throw=1' })
await step('health after a fault', { path: '/health?clear=1' })
await step('health again', { path: '/health' })
await step('free goods', { path: '/goods/free' })
await step('some free goods', { path: '/goods/free?after=1' })
await step('goods on shelves', {
  body: {
    firsts: [null, 1, 2, 9],
    items: [{ id: 1, shelf: 1 }, { id: 2, shelf: 3 }, { id: 3, shelf: null }, { id: 4, shelf: 4 }],
    shelves: [{ id: 3, parent: 2 }, { id: 2, parent: 1 }, { id: 1, parent: null }, { id: 4, parent: null }],
  },
  method: 'POST',
  path: '/goods/on-shelves',
})
await step('totals', { path: '/totals' })
await step('some totals', { path: "/totals?name=O'Neil&least=3" })
await step('settings', { path: '/settings' })
for (const as of [undefined, 'guest', 'coach', 'admin']) {
  await step(`titles for ${as}`, { as, path: '/titles?without=x' })
  await step(`rights of ${as}`, { as, path: '/rights' })
}
await step('goods of no kind', { path: '/goods/of-no-kind' })
for (const least of [3, 100, 100]) {
  await step(`look around for ${least}`, { as: 'admin', method: 'POST', path: `/goods/look-around?least=${least}` })
}
for (const link of ['//', 5, ' /a b ', ' /a ', null]) {
  await step(`link ${link}`, { as: 'admin', body: { link }, method: 'PATCH', path: '/goods/1?depth=0' })
}
const redirect = { from: '/old', to: { type: 'reference', reference: { relationTo: 'news', value: 1 } } }
await step('redirect', { as: 'admin', body: redirect, method: 'POST', path: '/redirects?depth=0' })
await step('same redirect', { as: 'admin', body: redirect, method: 'POST', path: '/redirects' })
await step('redirect without login', { body: { from: '/a' }, method: 'POST', path: '/redirects' })
await step('change redirect', { as: 'coach', body: { from: '/older', madeBy: 3 }, method: 'PATCH', path: '/redirects/1?depth=0' })
await step('redirects', { path: '/redirects?where[changedBy][equals]=2&depth=1' })
await step('access to redirects', { path: '/redirects/access' })
await table('redirects', 'select id, "from", to_type, made_by_id, changed_by_id from redirects order by id')
await step('audit log', { as: 'admin', path: '/audit-log?sort=id&limit=0&depth=0' })
await step('logout', { as: 'admin', method: 'POST', path: '/users/logout' })
await run(`insert into payload_jobs (input, workflow_slug, task_slug, queue) values
  ('{"to":"board@club.test"}', 'report', null, 'default'),
  ('{"days":3}', null, 'remindMembers', 'default'),
  ('{}', 'report', null, 'default')`)
await step('schedule jobs', {
  headers: { authorization: 'Bearer cron' },
  path: '/payload-jobs/handle-schedules?queue=nightly',
})
await step('run jobs', { headers: { authorization: 'Bearer cron' }, path: '/payload-jobs/run?limit=10' })
await step('run jobs again', {
  headers: { authorization: 'Bearer cron' },
  path: '/payload-jobs/run?limit=10',
})
await table('jobs', 'select id, input, workflow_slug, task_slug, queue, has_error, total_tried, completed_at is null, error from payload_jobs order by id')
await table('job log', 'select _parent_id, task_slug, task_i_d, input, output, state, error from payload_jobs_log order by 1')
emails()
await table('audit log', 'select id, action, slug, document, user_id, ip, changes from audit_log order by id')
await table('logins', "select id, logins from users where logins is not null order by id")
await table('events', 'select e.id, place, places, team_id, visibility, l.title, l._locale from events e left join events_locales l on l._parent_id = e.id order by 1, 7')
finish()
