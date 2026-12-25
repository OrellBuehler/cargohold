import { readFileSync } from 'node:fs'
import path from 'node:path'
import { beforeEach, expect } from 'vitest'

const file = process.env.CARGOHOLD_SKIP
const skipped = new Set(file ? readFileSync(file, 'utf8').split('\n') : [])

beforeEach(({ skip }) => {
  const { currentTestName, testPath } = expect.getState()
  const id = [path.relative(path.join(process.cwd(), 'test'), testPath!), currentTestName]
    .join(' > ')
    .replaceAll(process.cwd(), '.')
    .replace(/\s+/g, ' ')
    .trim()
  if (skipped.has(id)) {
    skip('see compat/unreachable')
  }
})
