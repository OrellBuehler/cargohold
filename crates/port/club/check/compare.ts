import { SQL } from 'bun'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'

type Json = any
type Answer = { body: Json; headers: Record<string, string>; status: number }
type Request = {
  as?: string
  body?: Json
  form?: () => FormData
  headers?: Record<string, string>
  method?: string
  path: string
}

const servers = process.argv.slice(2).map((argument) => {
  const [url, database, log] = argument.split(',')
  return { database: new SQL(database), log, sessions: {} as Record<string, string | undefined>, url }
})
type Server = (typeof servers)[number]

let differences = 0
let total = 0

const day = 86_400_000
const hideNow = (text: string) =>
  Math.abs(Date.parse(text.replace(/^(\d{4})(\d\d)(\d\dT\d\d)(\d\d)(\d\dZ)$/, '$1-$2-$3:$4:$5')) - Date.now()) < 2 * day
    ? '<now>'
    : text

const clean = (value: Json): Json => {
  if (Array.isArray(value)) return value.map(clean)
  if (value && typeof value === 'object') {
    const isSplit = value.and?.length === 2 && value.and[0].entitySlug
    const parts = Object.entries<Json>(isSplit ? { ...value.and[0], ...value.and[1] } : value)
      .map(([name, part]) => {
        const isAudit = name === 'changes' && Array.isArray(part)
        const isListed = (change: Json) => change.field !== 'address' || change.to
        return [name, clean(isAudit ? part.filter(isListed) : part)] as const
      })
      .sort(([a], [b]) => (a < b ? -1 : 1))
    return Object.fromEntries(parts)
  }
  if (typeof value === 'number') return Math.abs(value * 1000 - Date.now()) < 40 * day ? '<seconds>' : value
  if (typeof value !== 'string') return value
  return value
    .replace(/eyJ[\w-]+\.[\w-]+\.[\w-]+/g, '<token>')
    .replace(/\d{4}-\d\d-\d\dT[\d:.]+Z|\d{8}T\d{6}Z|\w{3}, \d\d \w{3} \d{4} [\d:]+ GMT/g, hideNow)
    .replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f-]{22}|\b[0-9a-f]{24}\b/g, '<id>')
    .replace(/http:\/\/localhost:\d+/g, 'http://server')
    .replace(/state=[\w%.-]+/g, 'state=<state>')
}

const compare = (name: string, answers: Json[]) => {
  total++
  const [ours, theirs] = answers.map((answer) => JSON.stringify(clean(answer), null, 1).split('\n'))
  if (ours.join() === theirs.join()) return
  differences++
  console.log(`${name} differs`)
  for (const [sign, lines, others] of [['-', ours, theirs], ['+', theirs, ours]] as const) {
    const own = lines.filter((line) => !others.includes(line))
    for (const line of own.slice(0, 20)) console.log(`  ${sign} ${line.slice(0, 200)}`)
  }
}

const send = async ({ sessions, url }: Server, request: Request): Promise<Answer> => {
  const headers: Record<string, string> = { ...request.headers }
  if (request.as) headers.cookie = `club-token=${sessions[request.as]}`
  if (request.body) headers['content-type'] = 'application/json'
  const response = await fetch(`${url}/api${request.path}`, {
    body: request.form?.() ?? (request.body && JSON.stringify(request.body)),
    headers,
    method: request.method,
    redirect: 'manual',
  })
  const text = await response.text()
  const isJson = response.headers.get('content-type')?.includes('json')
  const names = ['cache-control', 'clear-site-data', 'content-disposition', 'content-type', 'location', 'set-cookie']
  return {
    body: isJson ? JSON.parse(text) : text,
    headers: Object.fromEntries(names.flatMap((name) => [[name, response.headers.get(name) ?? '']])),
    status: response.status,
  }
}

const step = async (name: string, request: Request, keep?: (body: Json, server: Server, answer: Answer) => void) => {
  const answers: Answer[] = []
  for (const server of servers) {
    const answer = await send(server, request)
    keep?.(answer.body, server, answer)
    answers.push(answer)
  }
  compare(name, answers)
}

const table = async (name: string, query: string) =>
  compare(name, await Promise.all(servers.map(async ({ database }) => [...(await database.unsafe(query))])))

const login = (as: string, email: string, password = 'test1234') =>
  step(
    `login ${as}`,
    { body: { email, password }, headers: { 'user-agent': 'check' }, method: 'POST', path: '/users/login' },
    (answer, { sessions }) => {
      sessions[as] = answer.token
    },
  )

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
for (const { database } of servers) await database.unsafe("update users set calendar_token = 'calendar' where id = 3")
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
for (const { database } of servers) await database.unsafe(`update users set link_hash = '${hash}' where id = 3`)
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
await step('audit log', { as: 'admin', path: '/audit-log?sort=id&limit=0&depth=0' })
await step('logout', { as: 'admin', method: 'POST', path: '/users/logout' })
for (const { database } of servers) {
  await database.unsafe(`insert into payload_jobs (input, workflow_slug, task_slug, queue) values
    ('{"to":"board@club.test"}', 'report', null, 'default'),
    ('{"days":3}', null, 'remindMembers', 'default'),
    ('{}', 'report', null, 'default')`)
}
await step('run jobs', { headers: { authorization: 'Bearer cron' }, path: '/payload-jobs/run?limit=10' })
await step('run jobs again', {
  headers: { authorization: 'Bearer cron' },
  path: '/payload-jobs/run?limit=10',
})
await table('jobs', 'select id, input, workflow_slug, task_slug, queue, has_error, total_tried, completed_at is null, error from payload_jobs order by id')
await table('job log', 'select _parent_id, task_slug, task_i_d, input, output, state, error from payload_jobs_log order by 1')
compare(
  'emails',
  servers.map(({ log }) =>
    readFileSync(log, 'utf8')
      .split('\n')
      .flatMap((line) => /Email attempted.*?Subject: '[^']*'/.exec(line)?.[0].replace('undefined', '') ?? [])
      .sort(),
  ),
)
await table('audit log', 'select id, action, slug, document, user_id, ip, changes from audit_log order by id')
await table('logins', "select id, logins from users where logins is not null order by id")
await table('events', 'select e.id, place, places, team_id, visibility, l.title, l._locale from events e left join events_locales l on l._parent_id = e.id order by 1, 7')
console.log(`${total - differences} of ${total} answers and tables are the same`)
process.exit(differences ? 1 : 0)
