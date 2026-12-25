import type { Reporter, SerializedError, TestModule } from 'vitest/node'

import { appendFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'

const clean = (name: string) => name.replaceAll(process.cwd(), '.').replace(/\s+/g, ' ').trim()

const message = (errors: ReadonlyArray<{ message?: string }>) =>
  errors.map((error) => error.message ?? String(error)).join('\n')

export class ResultsReporter implements Reporter {
  constructor(private readonly file: string) {
    writeFileSync(file, '')
  }

  onTestModuleEnd(module: TestModule) {
    const name = path.relative(path.join(process.cwd(), 'test'), module.moduleId)
    const seen = new Map<string, number>()

    for (const test of module.children.allTests()) {
      const parts = [clean(test.name)]
      let parent = test.parent
      while (parent.type === 'suite') {
        parts.unshift(clean(parent.name))
        parent = parent.parent
      }
      const id = [name, ...parts].join(' > ')
      const count = (seen.get(id) ?? 0) + 1
      seen.set(id, count)

      const result = test.result()
      const diagnostic = test.diagnostic()
      this.write({
        type: 'test',
        duration: diagnostic?.duration ?? 0,
        error: result.state === 'failed' ? message(result.errors) : undefined,
        flaky: diagnostic?.flaky || undefined,
        id: count === 1 ? id : `${id} #${count}`,
        state: test.options.mode === 'todo' ? 'todo' : result.state,
      })
    }

    const errors = [...module.errors(), ...this.suiteErrors(module)]
    const { collectDuration, duration, setupDuration } = module.diagnostic()
    this.write({
      type: 'file',
      duration: collectDuration + duration + setupDuration,
      error: errors.length ? message(errors) : undefined,
      file: name,
    })
  }

  onTestRunEnd(_modules: ReadonlyArray<TestModule>, unhandled: ReadonlyArray<SerializedError>) {
    this.write({ type: 'end', error: unhandled.length ? message(unhandled) : undefined })
  }

  private *suiteErrors(module: TestModule) {
    for (const suite of module.children.allSuites()) {
      yield* suite.errors()
    }
  }

  private write(line: object) {
    appendFileSync(this.file, JSON.stringify(line) + '\n')
  }
}
