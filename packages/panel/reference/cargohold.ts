import { readFile, rm, writeFile } from 'node:fs/promises'
import http from 'node:http'
import path from 'node:path'

import { app, config, configPath, dist, port } from './start.ts'

import { answerSite } from './site.ts'
import { seedOnce } from './snapshot.ts'

import { getUploadDirectories } from '../__helpers/shared/clearAndSeed/getUploadDirectories.ts'
import { getTestDataConfig } from '../__helpers/shared/clearAndSeed/testDataConfig.ts'
import { localAPIEndpoint } from '../__helpers/shared/sdk/endpoint.ts'

const requestsAsInTests = `<script>
  {
    const element = document.getElementById('cargohold')
    const boot = JSON.parse(element.textContent)
    boot.routes.panel = '/_serverFn'
    element.textContent = JSON.stringify(boot)
  }
</script>
</body>`

const startPage = path.join(dist, 'index.html')
const html = await readFile(startPage, 'utf8')
await writeFile(startPage, html.replace('</body>', () => requestsAsInTests))

process.env.CARGOHOLD_PANEL_DIR = dist
process.env.CARGOHOLD_TARGET = 'cargohold'

const overlay = `../__overlay-${port}`
const { getPayload } = await import(`${overlay}/payload.ts`)
const { getServer } = await import(`${overlay}/server.ts`)

const payload = await getPayload({ config, configPath })
const server = getServer(config)
const basePath = process.env.NEXT_BASE_PATH ?? ''
const api = `${basePath}${config.routes.api}`
const panel = `${basePath}/_serverFn/`

const running = new Set<Promise<void>>()

const folders = getUploadDirectories({ payload })
const seed = seedOnce(folders, async () => getTestDataConfig(config)?.seed?.(payload))

const reset = async (url: URL) => {
  await Promise.all(running)
  await server.reset()
  await Promise.all(folders.map((folder) => rm(folder, { force: true, recursive: true })))
  if (url.searchParams.get('deleteOnly') !== 'true') {
    await seed()
  }
}

let resets = Promise.resolve()

const reInitialize = async (request: Request) => {
  const done = resets.then(() => reset(new URL(request.url)))
  resets = done.catch(() => undefined)
  try {
    await done
    return Response.json({ message: 'Database reset and seed run successfully.' })
  } catch (error) {
    console.error(error)
    return Response.json({ message: String(error) }, { status: 500 })
  }
}

const callLocalAPI = async (request: Request) => {
  const me = await fetch(new URL(`${api}/${config.admin.user}/me`, server.url))
  const { user } = (await me.json()) as any
  return localAPIEndpoint.handler(Object.assign(request, { payload, user }) as any)
}

const endpoints: Record<string, (request: Request) => Promise<Response> | Response> = {
  '/__reference/notes': () => Response.json({}),
  [`${api}/local-api`]: callLocalAPI,
  [`${api}/re-initialize`]: reInitialize,
}

const pass = (incoming: http.IncomingMessage, outgoing: http.ServerResponse) => {
  const { hostname, port } = server.url
  const url = incoming.url!
  const request = http.request(
    {
      headers: incoming.rawHeaders as any,
      hostname,
      method: incoming.method,
      path: url.startsWith(panel) ? `${api}/panel/${url.slice(panel.length)}` : url,
      port,
    },
    (answer) => {
      if (outgoing.destroyed) {
        answer.resume()
        return
      }
      outgoing.writeHead(answer.statusCode!, answer.statusMessage, answer.rawHeaders)
      answer.pipe(outgoing)
      outgoing.on('close', () => answer.resume())
    },
  )
  const done = new Promise<void>((resolve) => request.on('close', resolve))
  running.add(done)
  void done.then(() => running.delete(done))
  incoming.on('close', () => incoming.complete || request.destroy())
  request.on('error', (error) => {
    console.error(error)
    outgoing.headersSent ? outgoing.destroy() : outgoing.writeHead(502).end(String(error))
  })
  incoming.pipe(request)
}

http
  .createServer(async (incoming, outgoing) => {
    const url = `http://localhost:${port}${incoming.url}`
    const { pathname } = new URL(url)
    const site = answerSite(pathname)
    const answer = site ? () => site : endpoints[pathname]
    if (!answer) {
      await resets
      return pass(incoming, outgoing)
    }
    const chunks: Buffer[] = []
    for await (const chunk of incoming) {
      chunks.push(chunk)
    }
    const response = await answer(
      new Request(url, {
        body: chunks.length ? Buffer.concat(chunks) : undefined,
        headers: { 'content-type': 'application/json' },
        method: incoming.method,
      }),
    )
    outgoing.writeHead(response.status, Object.fromEntries(response.headers))
    outgoing.end(await response.text())
  })
  .listen(Number(port), async () => {
    await reInitialize(new Request(`http://localhost:${port}/`))
    console.log(`${app} is ready on port ${port}`)
  })
