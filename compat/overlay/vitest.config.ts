import { defineConfig } from 'vitest/config'

import base from '../../vitest.config.ts'
import { cargoholdPlugin } from './plugin.ts'
import { ResultsReporter } from './reporter.ts'

const projects = (base.test?.projects ?? []) as any[]
const int = projects.find((project) => project.test?.name === 'int')

const replace = process.env.CARGOHOLD_TARGET !== 'payload' || Boolean(process.env.CARGOHOLD_TRANSCRIPT)

if (!int) {
  throw new Error('Payload no longer has a Vitest project named int')
}

export default defineConfig({
  ...base,
  test: {
    ...base.test,
    projects: [
      {
        ...int,
        plugins: [cargoholdPlugin(replace)],
        test: { ...int.test, setupFiles: [int.test.setupFiles ?? [], './test/__cargohold/skip.ts'].flat() },
      },
    ],
    reporters: [new ResultsReporter(process.env.CARGOHOLD_RESULTS!)],
    retry: Number(process.env.CARGOHOLD_RETRY ?? 0),
  },
})
