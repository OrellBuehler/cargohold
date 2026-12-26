import type { Payload, SanitizedConfig } from 'payload'

import { _internal_jobSystemGlobals as jobGlobals } from 'payload'
import { spawn, type ChildProcess } from 'node:child_process'
import http from 'node:http'
import path from 'node:path'
import readline from 'node:readline'

import { errorFromWire } from './errors.ts'
import { markMissing, markTouched } from './touched.ts'
import { argsToWire, fromWire, toWire } from './wire.ts'

const testDir = path.resolve(import.meta.dirname, '..')

export const appName = (configPath: string) =>
  path
    .relative(testDir, configPath)
    .replaceAll(path.sep, '/')
    .replace(/\.[jt]s$/, '')
    .replace(/\/config$/, '')

export const environment = () => ({
  ...process.env,
  DATABASE_URL: process.env.POSTGRES_URL ?? process.env.SQLITE_URL ?? process.env.MONGODB_URL,
})

const configValues = [
  'cors',
  'csrf',
  'defaultDepth',
  'graphQL.disable',
  'jobs.deleteJobOnComplete',
  'jobs.processingLease.duration',
  'jobs.processingLease.safetyBuffer',
  'localization.fallback',
  'serverURL',
  'upload.useTempFiles',
]

const databaseValues = [
  'allowAdditionalKeys',
  'allowIDOnCreate',
  'bulkOperationsSingleTransaction',
  'collation',
  'useJoinAggregations',
]

const read = (value: any, keys: string) =>
  keys.split('.').reduce((part, key) => part?.[key], value)

const RealDate = Date

const frozenTime = () =>
  Date === RealDate && String(jobGlobals.getCurrentDate).includes('new Date()')
    ? null
    : jobGlobals.getCurrentDate().getTime()

const readValues = (payload: Payload) =>
  new Map<string, unknown>([
    ...configValues.map((name) => [name, read(payload.config, name)] as const),
    ...databaseValues.map((name) => [`db.${name}`, read(payload.db, name)] as const),
    ['jobs.now', frozenTime()],
    ['jobs.shouldAutoRun', jobGlobals.shouldAutoRun],
    ['jobs.shouldAutoSchedule', jobGlobals.shouldAutoSchedule],
  ])

export class Server {
  private readonly agent = new http.Agent({ keepAlive: true })
  private changing: Promise<void> = Promise.resolve()
  private payload?: Payload
  private timer?: NodeJS.Timeout
  private values = new Map<string, unknown>()

  private constructor(
    private readonly child: ChildProcess,
    readonly url: URL,
  ) {}

  static async start(configPath: string, changes: Record<string, string>) {
    const binary = process.env.CARGOHOLD_TESTAPP
    if (!binary) {
      throw new Error('CARGOHOLD_TESTAPP is not set')
    }
    const app = appName(configPath)
    const child = spawn(
      binary,
      [app, '--port', '0', '--dir', path.dirname(configPath), '--stop-with-stdin'],
      {
        env: { ...environment(), ...changes },
        stdio: ['pipe', 'pipe', 'pipe'],
      },
    )
    let said = ''
    child.stderr!.on('data', (text) => {
      process.stderr.write(text)
      said = `${said}${text}`.slice(-1000)
    })

    const url = await new Promise<URL>((resolve, reject) => {
      const lines = readline.createInterface({ input: child.stdout! })
      const timer = setTimeout(() => {
        child.kill('SIGKILL')
        reject(new Error(`${app} did not say it is ready within 30 seconds`))
      }, 30_000)
      child.once('error', (error) => {
        clearTimeout(timer)
        reject(error)
      })
      child.once('close', (code) => {
        clearTimeout(timer)
        reject(
          new Error(
            code === 3
              ? `${app} is not ported to Rust yet`
              : `${app} stopped with exit code ${code}: ${said.trim().split('\n').at(-1)}`,
          ),
        )
      })
      lines.on('line', (line) => {
        if (!line.startsWith('{"')) {
          return
        }
        const event = JSON.parse(line)
        if (event.event === 'ready') {
          clearTimeout(timer)
          resolve(new URL(event.url))
        }
      })
    })

    return new Server(child, url)
  }

  watch(payload: Payload) {
    this.payload = payload
    this.values = readValues(payload)
      .set('jobs.now', null)
      .set('jobs.shouldAutoRun', true)
      .set('jobs.shouldAutoSchedule', true)
    this.timer = setInterval(() => this.sendChangedValues().catch(() => {}), 200).unref()
  }

  private sendChangedValues() {
    const now = readValues(this.payload!)
    const send = async () => {
      const changed = [...now].filter(
        ([name, value]) => JSON.stringify(value) !== JSON.stringify(this.values.get(name)),
      )
      if (!changed.length) {
        return
      }
      const response = await this.request(
        new Request('http://cargohold/__test/config', {
          body: JSON.stringify(
            Object.fromEntries(changed.map(([name, value]) => [name, toWire(value)])),
          ),
          headers: { 'content-type': 'application/json' },
          method: 'POST',
        }),
      )
      if (!response.ok) {
        throw new Error(`Cargohold cannot change ${changed.map(([name]) => name).join(', ')}`)
      }
      this.values = now
    }
    this.changing = this.changing.then(send, send)
    return this.changing
  }

  async call(target: 'db' | 'payload', method: string, args: unknown) {
    markTouched()
    await this.sendChangedValues()
    const response = await this.request(
      new Request('http://cargohold/__test/call', {
        body: JSON.stringify({ args: await argsToWire(args), method, target }),
        headers: { 'content-type': 'application/json' },
        method: 'POST',
      }),
    )
    const answer = await response.json()
    if (!answer.ok) {
      throw errorFromWire(answer.error)
    }
    return fromWire(answer.result)
  }

  async reset() {
    await this.sendChangedValues()
    const response = await this.request(
      new Request('http://cargohold/__test/reset', { method: 'POST' }),
    )
    if (!response.ok) {
      throw new Error(`Reset failed with ${response.status}: ${await response.text()}`)
    }
  }

  async send(request: Request): Promise<Response> {
    markTouched()
    await this.sendChangedValues()
    return this.request(request)
  }

  private async request(request: Request): Promise<Response> {
    const target = new URL(request.url)
    const body = Buffer.from(await request.arrayBuffer())
    const headers = Object.fromEntries(request.headers)
    delete headers['content-length']
    if (body.length) {
      headers['content-length'] = String(body.length)
    }

    return new Promise((resolve, reject) => {
      const outgoing = http.request(
        {
          agent: this.agent,
          headers: { host: target.host, ...headers },
          hostname: this.url.hostname,
          method: request.method,
          path: target.pathname + target.search,
          port: this.url.port,
        },
        (incoming) => {
          const chunks: Buffer[] = []
          incoming.on('data', (chunk) => chunks.push(chunk))
          incoming.on('error', reject)
          incoming.on('end', () => {
            const answer = new Headers()
            for (let i = 0; i < incoming.rawHeaders.length; i += 2) {
              answer.append(incoming.rawHeaders[i]!, incoming.rawHeaders[i + 1]!)
            }
            const status = incoming.statusCode!
            const empty = [101, 204, 205, 304].includes(status)
            const content = Buffer.concat(chunks)
            if (content.includes('is not implemented yet')) {
              markMissing()
            }
            resolve(
              new Response(empty ? null : content, {
                headers: answer,
                status,
                statusText: incoming.statusMessage,
              }),
            )
          })
        },
      )
      outgoing.on('error', reject)
      outgoing.end(body)
    })
  }

  async stop() {
    clearInterval(this.timer)
    this.agent.destroy()
    if (this.child.exitCode !== null) {
      return
    }
    await new Promise<void>((resolve) => {
      const timer = setTimeout(() => this.child.kill('SIGKILL'), 5000)
      this.child.once('exit', () => {
        clearTimeout(timer)
        resolve()
      })
      this.child.stdin!.end()
    })
  }
}

const servers = new WeakMap<SanitizedConfig, Server>()

export const setServer = (config: SanitizedConfig, server: Server) => servers.set(config, server)

export const getServer = (config: SanitizedConfig) => {
  const server = servers.get(config)
  if (!server) {
    throw new Error('No Cargohold server is running for this config')
  }
  return server
}
