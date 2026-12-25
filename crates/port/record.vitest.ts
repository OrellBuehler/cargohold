import path from 'node:path'
import { defineConfig } from 'vitest/config'

import base from '../../vitest.config.ts'

const testDir = path.join(process.cwd(), 'test')
const configs = new Set(process.env.RECORDER_CONFIGS!.split('\n'))
const recorder = JSON.stringify(path.join(testDir, '__recorder/recorder.ts'))
const projects = (base.test?.projects ?? []) as any[]
const int = projects.find((project) => project.test?.name === 'int')

const record = {
  name: 'cargohold-recorder',
  enforce: 'pre' as const,
  transform(code: string, id: string) {
    const file = path.relative(testDir, id)
    if (!configs.has(file)) {
      return
    }
    const app = file.replace(/\.[jt]s$/, '').replace(/\/config$/, '')
    const options = JSON.stringify({ app, folder: process.env.RECORDER_FOLDER })
    return `import { record as recordCalls } from ${recorder}
const recorded = (config: any) => buildConfig(recordCalls(config, ${options}))
const recordedWithDefaults = ({ config, ...rest }: any) =>
  buildConfigWithDefaults({ ...rest, config: recordCalls(config, ${options}) })
${code.replace(/\bbuildConfig(WithDefaults)?\(/g, 'recorded$1(')}`
  },
}

export default defineConfig({
  ...base,
  test: { ...base.test, projects: [{ ...int, plugins: [record] }] },
})
