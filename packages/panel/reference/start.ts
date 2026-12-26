import type { SanitizedConfig } from 'payload'

import { spawnSync } from 'node:child_process'
import { existsSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { parseArgs } from 'node:util'

import { appComponents, setAppNames } from './names.ts'

const { positionals, values: options } = parseArgs({
  allowPositionals: true,
  options: {
    build: { type: 'string' },
    port: { default: '3000', type: 'string' },
    work: { type: 'string' },
  },
})

const testDir = path.resolve(import.meta.dirname, '..')
export const [app = '_community'] = positionals
const [suite, configFile = 'config.ts'] = app.split('#') as [string, string?]
export const suiteDir = path.join(testDir, suite)
const workDir = path.resolve(options.work!)

export const { port } = options
export const configPath = path.join(suiteDir, configFile)
export const dist = path.join(workDir, 'dist')

process.env.PORT = port
process.env.PAYLOAD_CONFIG_PATH = configPath
process.env.PAYLOAD_FRAMEWORK = process.env.CARGOHOLD_TESTAPP ? 'next' : 'tanstack-start'
process.env.PAYLOAD_DROP_DATABASE ??= 'true'
process.chdir(workDir)

const { generateImportMap } = await import('payload')

export const config: SanitizedConfig = await (await import(pathToFileURL(configPath).href)).default

const importMapFile = path.join(suiteDir, `.panel-import-map-${port}.js`)
config.admin.importMap.importMapFile = importMapFile
await generateImportMap(config, { force: true, log: false })
export const { importMap } = await import(pathToFileURL(importMapFile).href)
rmSync(importMapFile)
setAppNames(importMap)

const componentsFile = path.join(workDir, 'components.json')
const components = Object.entries(appComponents()).map(([name, component]) => [
  name,
  { browserSafe: true, component },
])
writeFileSync(componentsFile, JSON.stringify(Object.fromEntries(components), null, 2))
const built = spawnSync(
  'bun',
  [
    options.build!,
    '--components',
    componentsFile,
    '--out',
    dist,
    ...[suiteDir, testDir]
      .map((folder) => path.join(folder, 'app/(payload)/custom.css'))
      .filter(existsSync)
      .slice(0, 1)
      .flatMap((file) => ['--styles', file]),
    ...(process.env.PANEL_PRODUCTION ? [] : ['--development']),
  ],
  { stdio: 'inherit' },
)
if (built.status !== 0) {
  process.exit(1)
}
