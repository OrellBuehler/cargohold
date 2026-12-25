import { appendFileSync } from 'node:fs'
import { expect } from 'vitest'

let last: string | undefined
let paused = false

export const markTouched = () => {
  const { currentTestName, testPath } = expect.getState()
  const file = process.env.CARGOHOLD_TOUCHED
  if (file && !paused && currentTestName && currentTestName !== last) {
    last = currentTestName
    appendFileSync(file, JSON.stringify({ test: currentTestName, testPath }) + '\n')
  }
}

export const withoutTouching = async <T>(run: () => Promise<T>): Promise<T> => {
  paused = true
  try {
    return await run()
  } finally {
    paused = false
  }
}
