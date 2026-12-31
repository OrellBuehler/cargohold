import http from 'node:http'
import { createRequire } from 'node:module'
import { Readable } from 'node:stream'
import { pathToFileURL } from 'node:url'

const send = globalThis.fetch
globalThis.fetch = (url, init) =>
  String(url).includes('nominatim') ? Promise.reject(new TypeError('fetch failed')) : send(url, init)
const [folder, port] = process.argv.slice(2)
const payload = createRequire(`${folder}/`).resolve('payload')
const { getPayload, handleEndpoints } = await import(pathToFileURL(payload).href)
const { default: config } = await import(pathToFileURL(`${folder}/src/payload.config.ts`).href)
await getPayload({ config })
http
  .createServer(async (req, res) => {
    req.headers['x-forwarded-for'] ??= req.socket.remoteAddress
    req.headers['x-forwarded-host'] ??= req.headers.host
    req.headers['x-forwarded-port'] ??= port
    req.headers['x-forwarded-proto'] ??= 'http'
    const hasBody = !['GET', 'HEAD'].includes(req.method)
    const request = new Request(`http://localhost:${port}${req.url}`, {
      body: hasBody ? Readable.toWeb(req) : undefined,
      duplex: 'half',
      headers: req.headers,
      method: req.method,
    })
    const response = await handleEndpoints({ config, request })
    res.statusCode = response.status
    for (const [name, value] of response.headers) if (name !== 'set-cookie') res.setHeader(name, value)
    const cookies = response.headers.getSetCookie()
    if (cookies.length) res.setHeader('set-cookie', cookies)
    res.end(Buffer.from(await response.arrayBuffer()))
  })
  .listen(Number(port), '127.0.0.1', () => console.log('ready'))
