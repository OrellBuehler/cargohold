import { $ } from 'bun'
import { cp, exists, mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { parseArgs } from 'node:util'

import {
  cpuSeconds,
  load,
  median,
  memory,
  otherCPUs,
  type Server,
  serve,
  serverCPUs,
  until,
} from './measure'
import { environment, setUp } from './original'
import app from './website'

const { values: options } = parseArgs({
  options: {
    only: { type: 'string', default: 'start,load,upload,website,change' },
    out: { type: 'string' },
    seconds: { type: 'string', default: '8' },
    work: { type: 'string', default: '/tmp/cargohold-bench' },
  },
})
const parts = options.only.split(',')
const seconds = Number(options.seconds)
const repository = path.resolve(import.meta.dir, '..')
const work = path.resolve(options.work)
const original = path.join(work, app.template)
const portedFolder = path.join(work, 'ported')
const container = 'cargohold-bench'
const database = (name: string) => `postgres://postgres:bench@127.0.0.1:5434/${name}`

const log = (text: string) => console.error(text)
const round = (value: number) => Number(value.toPrecision(3))

const startPostgres = async () => {
  await $`docker rm -f ${container}`.quiet().nothrow()
  await $`docker run -d --name ${container} --cpuset-cpus ${otherCPUs} -p 127.0.0.1:5434:5432 -e POSTGRES_PASSWORD=bench postgres:18`.quiet()
  await until(async () => (await sql('postgres', 'select 1')).exitCode === 0, 60, 500)
}

const sql = (name: string, text: string) =>
  $`docker exec ${container} psql -h 127.0.0.1 -U postgres -c ${text} ${name}`.quiet().nothrow()

type Side = {
  build: { command: string[]; cwd: string; env: Record<string, string | undefined> }
  change: { file: string; from: string; to: string }
  develop: (port: number) => { command: string[]; cwd: string; env: Record<string, string | undefined> }
  serve: (port: number) => Parameters<typeof serve>[0]
}

const sides = {
  original: {
    build: {
      command: ['node_modules/.bin/next', 'build'],
      cwd: original,
      env: environment(database('original')),
    },
    change: { ...app.change.original, file: path.join(original, app.change.original.file) },
    develop: (port) => ({
      command: ['node_modules/.bin/next', 'dev', '-p', String(port)],
      cwd: original,
      env: environment(database('original')),
    }),
    serve: (port) => ({
      command: ['node_modules/.bin/next', 'start', '-p', String(port)],
      cwd: original,
      env: environment(database('original')),
      port,
      ready: app.warmUp,
    }),
  },
  ported: {
    build: {
      command: ['cargo', 'build', '--release', '--quiet', '-p', app.crate],
      cwd: repository,
      env: { ...process.env, CARGOHOLD_PANEL_DIR: path.join(repository, app.panel) },
    },
    change: { ...app.change.ported, file: path.join(repository, app.change.ported.file) },
    develop: (port) => ({
      command: [path.join(repository, 'target/debug/cargohold'), 'dev', '--port', String(port)],
      cwd: path.join(repository, app.folder),
      env: environment(database('ported')),
    }),
    serve: (port) => ({
      command: [path.join(repository, 'target/release', app.crate), 'start', '--port', String(port)],
      cwd: portedFolder,
      env: environment(database('ported')),
      port,
      ready: app.warmUp,
    }),
  },
} satisfies Record<string, Side>

const post = async (server: Server, address: string, body: object, token?: string) => {
  const answer = await fetch(server.url + address, {
    body: JSON.stringify(body),
    headers: {
      'content-type': 'application/json',
      ...(token ? { authorization: `JWT ${token}`, cookie: `payload-token=${token}` } : {}),
    },
    method: 'POST',
  })
  if (!answer.ok) throw new Error(`${address} answered ${answer.status}: ${await answer.text()}`)
  return answer.json()
}

const prepare = async () => {
  log('Starting Postgres')
  await startPostgres()
  await sql('postgres', 'create database original')
  await mkdir(work, { recursive: true })
  if (await exists(path.join(original, '.next/BUILD_ID'))) {
    await $`node_modules/.bin/payload migrate`.cwd(original).env(sides.original.build.env as never).quiet()
  } else {
    log('Building the original')
    await setUp(app.template, original, database('original'))
  }
  log('Building the port')
  await $`cargo build --quiet -p cargohold-cli -p ${app.crate}`.cwd(repository)
  await $`${path.join(repository, 'target/debug/cargohold')} panel`.cwd(path.join(repository, app.folder)).quiet()
  await $`cargo build --release --quiet -p ${app.crate}`
    .cwd(repository)
    .env(sides.ported.build.env as never)

  log('Filling the database')
  await rm(path.join(original, 'public/media'), { force: true, recursive: true })
  const { server } = await serve(sides.original.serve(3100))
  const { token } = await post(server, '/api/users/first-register', app.user)
  await post(server, app.seed.original, {}, token)
  await server.stop()
  await sql('postgres', 'create database ported template original')
  await rm(portedFolder, { force: true, recursive: true })
  await cp(path.join(original, 'public/media'), path.join(portedFolder, 'media'), {
    recursive: true,
  })
}

const measureStart = async (side: Side) => {
  const starts: number[] = []
  for (let run = 0; run < 10; run += 1) {
    const { server, startMs } = await serve(side.serve(3100))
    starts.push(startMs)
    await server.stop()
  }
  return {
    fastestMs: round(Math.min(...starts)),
    medianMs: round(median(starts)),
    slowestMs: round(Math.max(...starts)),
  }
}

const measureLoad = async (side: Side) => {
  const { server } = await serve(side.serve(3100))
  const idleMB = round(await memory(await server.pids()))
  const { token } = await post(server, app.login.path, app.login.body)
  const requests: Record<string, object> = {}
  for (const request of app.requests) {
    const headers: Record<string, string> = { 'content-type': 'application/json' }
    if ('user' in request) headers.authorization = `JWT ${token}`
    await load(server, request, headers, 32, 3)
    const one = await load(server, request, headers, 1, seconds)
    const many = await load(server, request, headers, 32, seconds)
    requests[request.name] = {
      cpuMsPerRequest: round(many.cpuMsPerRequest),
      oneAtATime: { p50Ms: round(one.p50Ms), p99Ms: round(one.p99Ms) },
      with32Connections: {
        p50Ms: round(many.p50Ms),
        p99Ms: round(many.p99Ms),
        perSecond: round(many.perSecond),
      },
    }
    log(`  ${request.name}: ${JSON.stringify(requests[request.name])}`)
  }
  const busyMB = round(await memory(await server.pids()))
  await server.stop()
  return { memory: { afterLoadMB: busyMB, afterStartMB: idleMB }, requests }
}

const repeat = async (server: Server, times: number, run: () => Promise<unknown>) => {
  await run()
  const pids = await server.pids()
  const before = await cpuSeconds(pids)
  const all: number[] = []
  for (let index = 0; index < times; index += 1) {
    const start = performance.now()
    await run()
    all.push(performance.now() - start)
  }
  const cpuMs = ((await cpuSeconds(pids)) - before) * 1000
  return { cpuMs: round(cpuMs / times), medianMs: round(median(all)) }
}

const measureUpload = async (side: Side) => {
  const { server } = await serve(side.serve(3100))
  const { token } = await post(server, app.login.path, app.login.body)
  const file = Bun.file(path.join(repository, app.upload.file))
  const upload = async () => {
    const form = new FormData()
    form.set('file', file, 'bench.webp')
    form.set('_payload', JSON.stringify({ alt: 'Bench' }))
    const answer = await fetch(server.url + app.upload.path, {
      body: form,
      headers: { authorization: `JWT ${token}` },
      method: 'POST',
    })
    if (answer.status !== 201) throw new Error(await answer.text())
  }
  const result = {
    login: await repeat(server, 20, () => post(server, app.login.path, app.login.body)),
    uploadWithSizes: await repeat(server, 8, upload),
    memoryAfterUploadsMB: round(await memory(await server.pids())),
  }
  await server.stop()
  return result
}

const spawn = (one: { command: string[]; cwd: string; env: object }, errors: string) =>
  Bun.spawn(one.command, { ...one, env: one.env as never, stderr: Bun.file(errors), stdout: 'ignore' })

const measureChange = async (side: Side) => {
  const text = await readFile(side.change.file, 'utf8')
  const changed = text.replace(side.change.from, side.change.to)
  if (changed === text) throw new Error(`${side.change.file} looks different`)
  const status = async (port: number) =>
    (await fetch(`http://127.0.0.1:${port}${app.change.path}`, { signal: AbortSignal.timeout(30_000) }))
      .status
  const visible: number[] = []
  const builds: number[] = []
  const one = side.develop(3100)
  const child = spawn({ ...one, env: { ...one.env, PORT: '3100' } }, '/tmp/bench-develop.log')
  try {
    await until(async () => (await status(3100)) === 200, 600, 100)
    await fetch('http://127.0.0.1:3100/admin/login')
    for (let run = 0; run < 3; run += 1) {
      for (const [content, wanted] of [
        [changed, 403],
        [text, 200],
      ] as const) {
        await Bun.sleep(1500)
        await writeFile(side.change.file, content)
        visible.push(await until(async () => (await status(3100)) === wanted, 60, 20))
      }
    }
  } finally {
    await writeFile(side.change.file, text)
    await $`fuser -k -TERM 3100/tcp`.quiet().nothrow()
    child.kill()
    await child.exited
  }
  if (side === sides.original) {
    await rm(path.join(original, '.next/dev'), { force: true, recursive: true })
  }
  try {
    for (const content of [changed, text]) {
      await writeFile(side.change.file, content)
      const start = performance.now()
      const build = spawn(side.build, '/tmp/bench-build.log')
      if ((await build.exited) !== 0) throw new Error('The build failed, see /tmp/bench-build.log')
      builds.push(performance.now() - start)
    }
  } finally {
    await writeFile(side.change.file, text)
  }
  return {
    releaseBuildSeconds: round(Math.max(...builds) / 1000),
    visibleInDevelopmentMs: round(median(visible)),
  }
}

const measureWebsite = async (side: Side) => {
  const { server } = await serve(side.serve(3100))
  const page = { name: 'Front page', path: '/' }
  if (side === sides.original) {
    await load(server, page, {}, 32, 3)
    const totalMB = round(await memory(await server.pids()))
    await server.stop()
    return { totalMB }
  }
  const env = { ...environment(''), CARGOHOLD_URL: server.url }
  const web = path.join(repository, app.web)
  await $`bun install --frozen-lockfile`.cwd(web).quiet()
  await $`node_modules/.bin/next build`.cwd(web).env(env as never).quiet()
  const website = await serve({
    command: ['node_modules/.bin/next', 'start', '-p', '3200'],
    cwd: web,
    env,
    port: 3200,
    ready: page.path,
  })
  await load(website.server, page, {}, 32, 3)
  const cargoholdMB = round(await memory(await server.pids()))
  const websiteMB = round(await memory(await website.server.pids()))
  await website.server.stop()
  await server.stop()
  return { cargoholdMB, totalMB: cargoholdMB + websiteMB, websiteMB }
}

const measureClean = async (side: Side) => {
  const target = path.join(work, 'target')
  await rm(side === sides.original ? path.join(original, '.next') : target, {
    force: true,
    recursive: true,
  })
  const start = performance.now()
  const env = { ...side.build.env, CARGO_TARGET_DIR: target }
  const build = spawn({ ...side.build, env }, '/tmp/bench-build.log')
  if ((await build.exited) !== 0) throw new Error('The build failed, see /tmp/bench-build.log')
  return { seconds: round((performance.now() - start) / 1000) }
}

const folderMB = async (folder: string) =>
  Number((await $`du -sm --exclude=cache --exclude=dev ${folder}`.text()).split('\t')[0])

const results: Record<string, Record<string, object>> = {}
await prepare()
try {
  for (const [name, side] of Object.entries(sides)) {
    log(name)
    const result: Record<string, object> = {}
    if (parts.includes('start')) result.start = await measureStart(side)
    if (parts.includes('load')) result.load = await measureLoad(side)
    if (parts.includes('upload')) result.single = await measureUpload(side)
    if (parts.includes('website')) result.website = await measureWebsite(side)
    if (parts.includes('clean')) result.clean = await measureClean(side)
    if (parts.includes('change')) result.change = await measureChange(side)
    log(JSON.stringify(result, null, 2))
    results[name] = result
  }
  const program = path.join(repository, 'target/release', app.crate)
  results.size = {
    original: {
      'node_modules MB': await folderMB(path.join(original, 'node_modules')),
      '.next MB': await folderMB(path.join(original, '.next')),
    },
    ported: { 'program with panel MB': round((await stat(program)).size / 1024 / 1024) },
  }
} finally {
  await $`docker rm -f ${container}`.quiet().nothrow()
}
const cpu = /model name\s*: (.*)/.exec(await readFile('/proc/cpuinfo', 'utf8'))?.[1]
const text = JSON.stringify(
  { cpu, date: new Date().toISOString(), otherCPUs, secondsPerRequest: seconds, serverCPUs, ...results },
  null,
  2,
)
console.log(text)
if (options.out) await writeFile(options.out, text + '\n')
