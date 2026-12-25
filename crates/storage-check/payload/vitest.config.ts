import { defineConfig } from 'vitest/config'

import base from '../../vitest.config.ts'
import { cargoholdPlugin } from '../__cargohold/plugin.ts'
import { ResultsReporter } from '../__cargohold/reporter.ts'
import { storagePlugin } from './plugin.ts'

const projects = (base.test?.projects ?? []) as any[]
const int = projects.find((project) => project.test?.name === 'int')

export default defineConfig({
  ...base,
  test: {
    ...base.test,
    projects: [{ ...int, plugins: [cargoholdPlugin(false), storagePlugin()] }],
    reporters: [new ResultsReporter(process.env.CARGOHOLD_RESULTS!)],
  },
})
