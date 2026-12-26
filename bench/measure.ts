import { $, type Subprocess } from 'bun'
import { readdir, readFile } from 'node:fs/promises'

export const serverCPUs = process.env.SERVER_CPUS ?? '0,1'
export const otherCPUs = process.env.OTHER_CPUS ?? '2,3'

export const median = (values: number[]) => values.toSorted((a, b) => a - b)[values.length >> 1]!

export type Server = { pids: () => Promise<number[]>; stop: () => Promise<void>; url: string }

export const processTree = async (root: number) => {
  const parents = new Map<number, number>()
  for (const name of await readdir('/proc')) {
    if (!/^\d+$/.test(name)) continue
    const stat = await readFile(`/proc/${name}/stat`, 'utf8').catch(() => '')
    parents.set(Number(name), Number(stat.slice(stat.lastIndexOf(')') + 2).split(' ')[1]))
  }
  const tree = [root]
  for (const pid of tree) {
    for (const [child, parent] of parents) if (parent === pid) tree.push(child)
  }
  return tree
}

export const memory = async (pids: number[]) => {
  let total = 0
  for (const pid of pids) {
    const text = await readFile(`/proc/${pid}/smaps_rollup`, 'utf8').catch(() => '')
    total += Number(/^Pss:\s+(\d+)/m.exec(text)?.[1] ?? 0)
  }
  return total / 1024
}

export const cpuSeconds = async (pids: number[]) => {
  let ticks = 0
  for (const pid of pids) {
    const stat = await readFile(`/proc/${pid}/stat`, 'utf8').catch(() => '')
    const fields = stat.slice(stat.lastIndexOf(')') + 2).split(' ')
    ticks += Number(fields[11] ?? 0) + Number(fields[12] ?? 0)
  }
  return ticks / 100
}

export const until = async (check: () => Promise<boolean>, seconds: number, pause = 2) => {
  const start = performance.now()
  while (!(await check().catch(() => false))) {
    if (performance.now() - start > seconds * 1000) throw new Error(`Nothing after ${seconds} s`)
    await Bun.sleep(pause)
  }
  return performance.now() - start
}

const stopTree = async (child: Subprocess) => {
  const pids = await processTree(child.pid)
  for (const pid of pids.toReversed()) {
    try {
      process.kill(pid, 'SIGTERM')
    } catch {}
  }
  await child.exited
}

export const serve = async (args: {
  command: string[]
  cwd: string
  env: Record<string, string | undefined>
  port: number
  ready: string
  seconds?: number
}) => {
  const url = `http://127.0.0.1:${args.port}`
  const child = Bun.spawn(['taskset', '-c', serverCPUs, ...args.command], {
    cwd: args.cwd,
    env: { ...args.env, PORT: String(args.port) },
    stderr: Bun.file(`/tmp/bench-${args.port}.log`),
    stdout: 'ignore',
  })
  const answers = async () => (await fetch(url + args.ready)).ok
  const startMs = await until(answers, args.seconds ?? 60)
  const server: Server = {
    pids: () => processTree(child.pid),
    stop: () => stopTree(child),
    url,
  }
  return { server, startMs }
}

export type Load = {
  body?: object
  file?: string
  method?: string
  name: string
  path: string
  user?: boolean
}

const milliseconds = (text: string) => {
  const [, value, unit] = /([\d.]+)(us|ms|s|m)$/.exec(text) ?? []
  const factor = { m: 60_000, ms: 1, s: 1000, us: 0.001 }[unit ?? 'ms'] ?? 1
  return Number(value) * factor
}

export const load = async (
  server: Server,
  request: Load,
  headers: Record<string, string>,
  connections: number,
  seconds: number,
) => {
  const script = `/tmp/bench-${process.pid}.lua`
  const lines = [`wrk.method = "${request.method ?? 'GET'}"`]
  for (const [name, value] of Object.entries(headers)) lines.push(`wrk.headers["${name}"] = "${value}"`)
  if (request.body) lines.push(`wrk.body = ${JSON.stringify(JSON.stringify(request.body))}`)
  await Bun.write(script, lines.join('\n'))

  const pids = await server.pids()
  const before = await cpuSeconds(pids)
  const wrk = $`taskset -c ${otherCPUs} wrk -t1 -c${connections} -d${seconds}s --timeout 30s --latency -s ${script} ${server.url + request.path}`
  const text = await wrk.quiet().text()
  const cpu = (await cpuSeconds(pids)) - before
  if (/Non-2xx|Socket errors/.test(text)) throw new Error(`${request.name}:\n${text}`)
  const requests = Number(/(\d+) requests in/.exec(text)?.[1])
  const percentile = (name: string) =>
    milliseconds(new RegExp(`^ +${name}% +(\\S+)`, 'm').exec(text)?.[1] ?? '')
  return {
    cpuMsPerRequest: (cpu * 1000) / requests,
    p50Ms: percentile('50'),
    p99Ms: percentile('99'),
    perSecond: Number(/Requests\/sec:\s+([\d.]+)/.exec(text)?.[1]),
  }
}
