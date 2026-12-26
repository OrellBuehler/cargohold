import { environment } from './suites.ts'

export type Answer = { body: unknown; status: number }

export class Server {
  url = ''
  private child?: Bun.Subprocess
  private launches = 0
  private starting?: Promise<void>

  constructor(
    private readonly command: string[],
    private readonly env: Record<string, string>,
    private readonly log: string,
  ) {}

  start() {
    this.starting ??= this.launch().finally(() => {
      this.starting = undefined
    })
    return this.starting
  }

  stop() {
    this.child?.kill()
  }

  async restart(prepare: () => Promise<void>) {
    this.stop()
    await this.child?.exited
    await prepare()
    await this.start()
  }

  async send(path: string, init: RequestInit): Promise<Answer> {
    await this.starting
    const { child, url } = this
    try {
      const response = await fetch(`${url}${path}`, { ...init, signal: AbortSignal.timeout(20_000) })
      const text = (await response.text()).replaceAll(url, 'http://server')
      try {
        return { body: JSON.parse(text), status: response.status }
      } catch {
        return { body: text, status: response.status }
      }
    } catch (error) {
      await this.recover(child!, error as Error)
      return { body: (error as Error).message, status: 0 }
    }
  }

  private async recover(child: Bun.Subprocess, error: Error) {
    if (error.name === 'TimeoutError') {
      child.kill('SIGKILL')
    }
    const ended = await Promise.race([child.exited.then(() => true), Bun.sleep(2000).then(() => false)])
    if (ended && child === this.child) {
      await this.start()
    }
  }

  private async drain(reader: ReadableStreamDefaultReader<Uint8Array>) {
    while (!(await reader.read()).done);
  }

  private async launch() {
    const log = `${this.log}.${++this.launches}.log`
    const child = Bun.spawn([...this.command, '--port', '0', '--stop-with-stdin'], {
      env: {
        ...process.env,
        ...environment,
        ...this.env,
        ...(this.launches > 1 ? { PAYLOAD_DROP_DATABASE: 'false' } : {}),
      },
      stderr: Bun.file(log),
      stdin: 'pipe',
      stdout: 'pipe',
    })
    const reader = child.stdout.getReader()
    const decoder = new TextDecoder()
    let output = ''
    for (let part = await reader.read(); !part.done; part = await reader.read()) {
      output += decoder.decode(part.value, { stream: true })
      const line = output
        .split('\n')
        .find((text) => text.startsWith('{"') && text.includes('"ready"') && text.endsWith('}'))
      if (line) {
        this.url = JSON.parse(line).url
        this.child = child
        void this.drain(reader)
        return
      }
    }
    const reason = (await Bun.file(log).text()).split('\n').find((line) => /error|invalid|not implemented/i.test(line))
    throw new Error(`did not start, ${reason?.trim() ?? 'without an error'}, see ${log}`)
  }
}
