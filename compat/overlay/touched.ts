import { appendFileSync } from 'node:fs'
import { expect } from 'vitest'

const written = new Set<string>()
let paused = false

const mark = (missing: boolean) => {
  const { currentTestName, testPath } = expect.getState()
  const file = process.env.CARGOHOLD_TOUCHED
  const line = JSON.stringify({ missing, test: currentTestName, testPath })
  if (file && !paused && currentTestName && !written.has(line)) {
    written.add(line)
    appendFileSync(file, line + '\n')
  }
}

export const markTouched = () => mark(false)

export const markMissing = () => mark(true)

export const withoutTouching = async <T>(run: () => Promise<T>): Promise<T> => {
  paused = true
  try {
    return await run()
  } finally {
    paused = false
  }
}
