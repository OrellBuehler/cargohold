import { SQL } from 'bun'
import { readFileSync } from 'node:fs'

type Json = any
type Answer = { body: Json; headers: Record<string, string>; status: number }
type Request = {
  as?: string
  body?: Json
  form?: () => FormData
  headers?: Record<string, string>
  id?: string
  method?: string
  path: string
}

export const servers = process.argv.slice(2).map((argument) => {
  const [url, database, log] = argument.split(',')
  return { database, ids: {} as Record<string, string>, log, sessions: {} as Record<string, string | undefined>, url }
})
type Server = (typeof servers)[number]

const hidden = new Map<string, (value: Json) => Json>()
export const hide = (name: string, change: (value: Json) => Json) => hidden.set(name, change)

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
      .map(([name, part]) => [clean(name), clean(hidden.get(name)?.(part) ?? part)] as const)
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

export const compare = (name: string, answers: Json[]) => {
  total++
  const [ours, theirs] = answers.map((answer) => JSON.stringify(clean(answer), null, 1).split('\n'))
  if (process.env.SHOW) console.log(`${name}: ${JSON.stringify(clean(answers[0])).slice(0, 300)}`)
  if (ours.join() === theirs.join()) return
  differences++
  console.log(`${name} differs`)
  for (const [sign, lines, others] of [['-', ours, theirs], ['+', theirs, ours]] as const) {
    const own = lines.filter((line) => !others.includes(line))
    for (const line of own.slice(0, 20)) console.log(`  ${sign} ${line.slice(0, 200)}`)
  }
}

const send = async ({ ids, sessions, url }: Server, request: Request): Promise<Answer> => {
  const headers: Record<string, string> = { ...request.headers }
  const body = typeof request.body === 'function' ? request.body(url) : request.body
  if (request.as) headers.authorization = `JWT ${sessions[request.as]}`
  if (body) headers['content-type'] = 'application/json'
  const fill = (text: string) => text.replace(/<(\w+)>/g, (part, name) => ids[name] ?? part)
  const response = await fetch(`${url}/api${fill(request.path)}`, {
    body: request.form?.() ?? (body && fill(JSON.stringify(body))),
    headers,
    method: request.method,
    redirect: 'manual',
  })
  const text = await response.text()
  const isJson = response.headers.get('content-type')?.includes('json')
  const names = ['cache-control', 'clear-site-data', 'content-disposition', 'content-type', 'location', 'retry-after', 'set-cookie', 'x-checked']
  return {
    body: isJson ? JSON.parse(text) : text,
    headers: Object.fromEntries(names.flatMap((name) => [[name, response.headers.get(name) ?? '']])),
    status: response.status,
  }
}

export const step = async (name: string, request: Request, keep?: (body: Json, server: Server, answer: Answer) => void) => {
  const answers: Answer[] = []
  for (const server of servers) {
    const answer = await send(server, request)
    if (request.id) server.ids[request.id] = answer.body.doc?.id
    keep?.(answer.body, server, answer)
    answers.push(answer)
  }
  compare(name, answers)
}

export const login = (as: string, email: string, password = 'test1234') =>
  step(
    `login ${as}`,
    { body: { email, password }, headers: { 'user-agent': 'check' }, method: 'POST', path: '/users/login' },
    (answer, { sessions }) => {
      sessions[as] = answer.token
    },
  )

export const emails = () =>
  compare(
    'emails',
    servers.map(({ log }) =>
      readFileSync(log, 'utf8')
        .split('\n')
        .flatMap((line) => /Email attempted.*?Subject: '[^']*'/.exec(line)?.[0].replace('undefined', '') ?? [])
        .sort(),
    ),
  )

export const run = (query: string) =>
  Promise.all(
    servers.map(async ({ database }) => {
      const client = new SQL(database)
      const rows = await client.unsafe(query)
      await client.close()
      return [...rows]
    }),
  )

export const table = async (name: string, query: string) => compare(name, await run(query))

export const finish = () => {
  console.log(`${total - differences} of ${total} answers and tables are the same`)
  process.exit(differences ? 1 : 0)
}
