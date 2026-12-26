import type { SanitizedConfig } from 'payload'

import { globSync } from 'node:fs'
import http from 'node:http'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { parseArgs } from 'node:util'

import { appName } from './server.ts'
import { fromWire, toWire } from './wire.ts'

const testDir = path.resolve(import.meta.dirname, '..')

const { positionals, values: options } = parseArgs({
  allowPositionals: true,
  options: {
    dir: { type: 'string' },
    list: { type: 'boolean' },
    port: { default: '0', type: 'string' },
    'stop-with-stdin': { type: 'boolean' },
  },
})

const configs = new Map(
  globSync(['**/config.ts', '**/config.*.ts', '**/*.config.ts'], {
    cwd: testDir,
    exclude: (file) => file.includes('node_modules'),
  }).map((file) => [appName(path.join(testDir, file)), path.join(testDir, file)]),
)

if (options.list) {
  console.log(JSON.stringify([...configs.keys()].sort()))
  process.exit(0)
}

const app = positionals[0]!
const configPath = configs.get(app)
if (!configPath) {
  process.exit(3)
}

const started = Date.now()
const print = console.log
console.log = console.error
process.env.PAYLOAD_DISABLE_ADMIN = 'true'
process.env.PAYLOAD_DROP_DATABASE ??= 'true'
process.chdir(testDir)

const {
  _internal_jobSystemGlobals: jobGlobals,
  createPayloadRequest,
  getPayload,
} = await import('payload')
const { createTestRequestHandler } = await import('../__helpers/shared/createTestRequestHandler.ts')
const { empty } = await import('./empty.ts')
const config: SanitizedConfig = await (await import(pathToFileURL(configPath).href)).default
const payload: any = await getPayload({ config, cron: true })
const handle = createTestRequestHandler({ config })

// drizzle-kit, which only creates the tables, adds functions to every string that `for in` then finds
for (const name of Object.keys(String.prototype)) {
  Object.defineProperty(String.prototype, name, { enumerable: false })
}

const errorToWire = (error: any) => ({
  name: error?.name ?? 'Error',
  data: toWire(error?.data, 'data', true),
  isPublic: error?.isPublic,
  message: error?.message ?? String(error),
  status: error?.status,
})

const call = async ({ args, method, target }: any) => {
  const [owner, name] = method.includes('.') ? method.split('.') : [undefined, method]
  const base = target === 'db' ? payload.db : owner ? payload[owner] : payload
  const real = fromWire(args)
  if (real?.req?.headers) {
    real.req.headers = new Headers(real.req.headers)
  }
  if (owner === 'jobs' && real?.req) {
    real.req = await createPayloadRequest({ ...real.req, payload, req: real.req })
  }
  if (owner === 'kv') {
    return base[name](...(real ? [real.key, real.value] : []))
  }
  return base[name](real)
}

const change = (values: Record<string, unknown>) => {
  for (const [name, value] of Object.entries(values)) {
    if (name === 'jobs.now') {
      jobGlobals.getCurrentDate = () => (value ? new Date(value as number) : new Date())
      continue
    }
    const keys = name.split('.')
    const last = keys.pop()!
    const owners = keys[0] === 'db' ? [payload, config] : [config]
    for (const owner of owners) {
      const part =
        last in jobGlobals ? jobGlobals : keys.reduce((parent: any, key) => parent[key], owner)
      if (value === undefined) {
        delete part[last]
      } else {
        part[last] = value
      }
    }
  }
}

const answer = async (request: Request): Promise<Response> => {
  const { pathname } = new URL(request.url)
  if (pathname === '/__test/call') {
    try {
      const result = toWire(await call(await request.json()), 'result', true)
      return Response.json({ ok: true, result })
    } catch (error) {
      return Response.json({ error: errorToWire(error), ok: false })
    }
  }
  if (pathname === '/__test/config' && request.method === 'POST') {
    change(fromWire(await request.json()))
    return new Response(null, { status: 204 })
  }
  if (pathname === '/__test/reset') {
    await empty(payload, app)
    return new Response(null, { status: 204 })
  }
  const slug = pathname.slice(config.routes.api.length + 1).split('/')
  return handle({
    isGraphQL: `/${slug.join('/')}` === config.routes.graphQL && request.method === 'POST',
    request,
    slug: slug.map(decodeURIComponent),
  })
}

const server = http.createServer(async (incoming, outgoing) => {
  try {
    const chunks: Buffer[] = []
    for await (const chunk of incoming) {
      chunks.push(chunk)
    }
    const headers = new Headers()
    for (let i = 0; i < incoming.rawHeaders.length; i += 2) {
      headers.append(incoming.rawHeaders[i]!, incoming.rawHeaders[i + 1]!)
    }
    const request = new Request(`http://${incoming.headers.host}${incoming.url}`, {
      body: chunks.length ? Buffer.concat(chunks) : undefined,
      headers,
      method: incoming.method,
    })
    const response = await answer(request)
    const plain = Object.fromEntries(response.headers)
    delete plain['set-cookie']
    const body = Buffer.from(await response.arrayBuffer())
    if (request.method !== 'HEAD' && body.length) {
      plain['content-length'] = String(body.length)
    }
    const cookies = response.headers.getSetCookie()
    outgoing.writeHead(response.status, response.statusText, {
      ...plain,
      ...(cookies.length ? { 'set-cookie': cookies } : {}),
    })
    outgoing.end(body)
  } catch (error) {
    console.error(error)
    outgoing.writeHead(500).end(String(error))
  }
})

const stop = () => process.exit(0)
process.on('SIGTERM', stop)
if (options['stop-with-stdin']) {
  process.stdin.on('end', stop).resume()
}

server.listen(Number(options.port), '127.0.0.1', () => {
  const { port } = server.address() as { port: number }
  print(
    JSON.stringify({
      app,
      event: 'ready',
      startupMs: Date.now() - started,
      url: `http://127.0.0.1:${port}`,
    }),
  )
})
