import type { SanitizedConfig } from 'payload'

import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import http from 'node:http'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { parseArgs } from 'node:util'

import { appComponents, setAppNames } from './names.ts'
import { type App, callServerFunction, getLayout, getPage } from './page.ts'
import { notes } from './serialize.ts'

const { positionals, values: options } = parseArgs({
  allowPositionals: true,
  options: {
    build: { type: 'string' },
    port: { default: '3000', type: 'string' },
    work: { type: 'string' },
  },
})

const testDir = path.resolve(import.meta.dirname, '..')
const [app = '_community'] = positionals
const [suite, configFile = 'config.ts'] = app.split('#') as [string, string?]
const suiteDir = path.join(testDir, suite)
const configPath = path.join(suiteDir, configFile)
const workDir = path.resolve(options.work!)

process.env.PORT = options.port
process.env.PAYLOAD_CONFIG_PATH = configPath
process.env.PAYLOAD_FRAMEWORK = 'tanstack-start'
process.env.PAYLOAD_DROP_DATABASE ??= 'true'
process.chdir(workDir)

const { generateImportMap, getPayload } = await import('payload')
const { handleAPIRoute } = await import(
  '../../packages/tanstack-start/src/routes/rest/handler.server.ts'
)

const config: SanitizedConfig = await (await import(pathToFileURL(configPath).href)).default

const importMapFile = path.join(suiteDir, `.panel-import-map-${options.port}.js`)
config.admin.importMap.importMapFile = importMapFile
await generateImportMap(config, { force: true, log: false })
const { importMap } = await import(pathToFileURL(importMapFile).href)
rmSync(importMapFile)
setAppNames(importMap)

const componentsFile = path.join(workDir, 'components.json')
writeFileSync(componentsFile, JSON.stringify(appComponents(), null, 2))
const dist = path.join(workDir, 'dist')
const built = spawnSync(
  'bun',
  [
    options.build!,
    '--components',
    componentsFile,
    '--out',
    dist,
    ...[suiteDir, testDir]
      .map((folder) => path.join(folder, 'app/(payload)/custom.css'))
      .filter(existsSync)
      .slice(0, 1)
      .flatMap((file) => ['--styles', file]),
    ...(process.env.PANEL_PRODUCTION ? [] : ['--development']),
  ],
  { stdio: 'inherit' },
)
if (built.status !== 0) {
  process.exit(1)
}

await getPayload({ config, cron: true, importMap })

const target: App = { config, importMap }
const admin = config.routes.admin.replace(/\/$/, '')
const { api } = config.routes
const panel = '/_serverFn'
const basePath = process.env.NEXT_BASE_PATH ?? ''
const trailingSlash = process.env.NEXT_TRAILING_SLASH === 'true'
const assets = `${basePath}${admin}/_panel`
const html = readFileSync(path.join(dist, 'index.html'), 'utf8')

const types: Record<string, string> = {
  '.css': 'text/css',
  '.js': 'text/javascript',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.woff2': 'font/woff2',
}

const segmentsOf = (pathname: string) =>
  pathname.slice(admin.length).split('/').filter(Boolean).map(decodeURIComponent)

const searchParamsOf = ({ searchParams }: URL) =>
  Object.fromEntries(
    [...new Set(searchParams.keys())].map((key) => {
      const values = searchParams.getAll(key)
      return [key, values.length > 1 ? values : values[0]!]
    }),
  )

const answerDocument = async (request: Request, url: URL) => {
  const page = await getPage(target, request, {
    searchParams: searchParamsOf(url),
    segments: segmentsOf(url.pathname),
  })
  if (page.type === 'redirect') {
    const isLocal = page.url.startsWith('/') && !page.url.startsWith(`${basePath}/`)
    const location = isLocal ? `${basePath}${page.url}` : page.url
    return new Response(null, { headers: { location }, status: 307 })
  }
  const boot = {
    basePath,
    layout: await getLayout(target, request),
    page,
    routes: { admin: admin || '/', api, panel },
    trailingSlash,
  }
  const text = html
    .replaceAll('%ASSETS%', assets)
    .replace('%BOOT%', () => JSON.stringify(boot).replaceAll('<', '\\u003c'))
  return new Response(text, {
    headers: { 'cache-control': 'no-store', 'content-type': 'text/html; charset=utf-8' },
    status: page.notFound ? 404 : 200,
  })
}

const answerError = (error: any) => {
  console.error(error)
  return Response.json(
    { errors: [{ message: error?.message ?? String(error), name: error?.name }] },
    { status: error?.status ?? 500 },
  )
}

const answer = async (original: Request): Promise<Response> => {
  const url = new URL(original.url)
  if (url.pathname === '/__reference/notes') {
    return Response.json(Object.fromEntries([...notes].sort(([a], [b]) => a.localeCompare(b))))
  }
  if (url.pathname !== basePath && !url.pathname.startsWith(`${basePath}/`)) {
    return new Response('Not found', { status: 404 })
  }
  url.pathname = url.pathname.slice(basePath.length) || '/'
  const { pathname } = url
  if (pathname === api || pathname.startsWith(`${api}/`)) {
    return handleAPIRoute({ config, request: original })
  }
  const request = basePath ? new Request(url, original) : original
  if (pathname.startsWith(`${panel}/`)) {
    try {
      switch (pathname.slice(panel.length + 1)) {
        case 'layout':
          return Response.json(await getLayout(target, request))
        case 'page':
          return Response.json(await getPage(target, request, (await request.json()) as any))
        case 'server-function': {
          const { cookies, result } = await callServerFunction(target, request, await request.json())
          const response = Response.json(result ?? null)
          cookies.forEach((cookie) => response.headers.append('set-cookie', cookie))
          return response
        }
      }
    } catch (error) {
      return answerError(error)
    }
  }
  if (pathname.startsWith(`${admin}/_panel/`)) {
    const file = path.join(dist, 'assets', path.basename(pathname))
    if (existsSync(file)) {
      return new Response(readFileSync(file), {
        headers: {
          'cache-control': 'public, max-age=31536000, immutable',
          'content-type': types[path.extname(file)] ?? 'application/octet-stream',
        },
      })
    }
  }
  if (pathname === (admin || '/') || pathname.startsWith(`${admin}/`)) {
    return answerDocument(request, url)
  }
  return new Response('Not found', { status: 404 })
}

http
  .createServer(async (incoming, outgoing) => {
    try {
      const chunks: Buffer[] = []
      for await (const chunk of incoming) {
        chunks.push(chunk)
      }
      const headers = new Headers()
      for (let i = 0; i < incoming.rawHeaders.length; i += 2) {
        headers.append(incoming.rawHeaders[i]!, incoming.rawHeaders[i + 1]!)
      }
      const response = await answer(
        new Request(`http://${incoming.headers.host}${incoming.url}`, {
          body: chunks.length ? Buffer.concat(chunks) : undefined,
          headers,
          method: incoming.method,
        }),
      )
      const cookies = response.headers.getSetCookie()
      outgoing.writeHead(response.status, {
        ...Object.fromEntries([...response.headers].filter(([name]) => name !== 'set-cookie')),
        ...(cookies.length ? { 'set-cookie': cookies } : {}),
      })
      if (response.body) {
        for await (const chunk of response.body as any) {
          outgoing.write(chunk)
        }
      }
      outgoing.end()
    } catch (error) {
      console.error(error)
      outgoing.writeHead(500).end(String(error))
    }
  })
  .listen(Number(options.port), async () => {
    const seed = `http://localhost:${options.port}${basePath}${api}/re-initialize`
    await answer(new Request(seed, { method: 'POST' }))
    console.log(`${app} is ready on port ${options.port}`)
  })
