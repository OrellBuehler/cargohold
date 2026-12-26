import { $ } from 'bun'
import { mkdtemp, utimes } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'

import limits from './limits.json'
import { cpuSeconds, median, memory, serve } from './measure'
import app from './website'

const repository = path.resolve(import.meta.dir, '..')
const cwd = await mkdtemp(path.join(tmpdir(), 'cargohold-limits-'))
const env = { ...process.env, CARGOHOLD_PANEL_DIR: undefined, PAYLOAD_SECRET: 'limits' }

await $`cargo build --release --locked -p ${app.crate}`.cwd(repository)
const program = path.join(repository, 'target/release', app.crate)
await $`${program} migrate`.cwd(cwd).env(env as never)

const start = () =>
  serve({ command: [program, 'start', '--port', '3100'], cwd, env, port: 3100, ready: app.warmUp })

const starts: number[] = []
for (let run = 0; run < 10; run += 1) {
  const { server, startMs } = await start()
  starts.push(startMs)
  await server.stop()
}

let { server } = await start()
let pids = await server.pids()
const memoryAfterStartMB = await memory(pids)

const send = async (address: string, init: RequestInit = {}, token?: string) => {
  const headers = { 'content-type': 'application/json', ...(token && { authorization: `JWT ${token}` }) }
  const answer = await fetch(server.url + address, { ...init, headers })
  if (!answer.ok) throw new Error(`${address} answered ${answer.status}: ${await answer.text()}`)
  return answer.json()
}
const body = JSON.stringify(app.user)
const { token } = await send('/api/users/first-register', { body, method: 'POST' })
await send(app.seed.ported, { method: 'POST' }, token)
const memoryAfterUploadsMB = await memory(pids)
await server.stop()

server = (await start()).server
pids = await server.pids()
const cpuOf = async (name: string) => {
  const request = app.requests.find((one) => one.name === name)!
  const init = {
    method: 'method' in request ? request.method : 'GET',
    ...('body' in request && { body: JSON.stringify(request.body) }),
  }
  await send(request.path, init, token)
  const before = await cpuSeconds(pids)
  for (let run = 0; run < 500; run += 1) await send(request.path, init, token)
  return (((await cpuSeconds(pids)) - before) * 1000) / 500
}
const listCpuMs = await cpuOf('List of posts')
const changeCpuMs = await cpuOf('Change of a category')
const memoryAfterRequestsMB = await memory(pids)
await server.stop()

await $`cargo build --locked -p ${app.crate}`.cwd(repository)
const file = path.join(repository, app.change.ported.file)
await utimes(file, new Date(), new Date())
const before = performance.now()
await $`cargo build --locked -p ${app.crate}`.cwd(repository)

const found: Record<keyof typeof limits, number> = {
  startMs: median(starts),
  memoryAfterStartMB,
  memoryAfterUploadsMB,
  memoryAfterRequestsMB,
  listCpuMs,
  changeCpuMs,
  buildAfterChangeSeconds: (performance.now() - before) / 1000,
}
for (const [name, limit] of Object.entries(limits)) {
  const value = found[name as keyof typeof limits]
  if (value > limit) process.exitCode = 1
  console.log(`${value > limit ? 'TOO MUCH' : 'ok'}  ${name}: ${value.toFixed(1)}, limit ${limit}`)
}
