import { $, YAML } from 'bun'
import { cp, exists, mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import path from 'node:path'

import pin from '../payload.json'

export const compatDir = path.resolve(import.meta.dir, '..')
export const repositoryDir = path.resolve(compatDir, '..')
export const payloadDir = process.env.PAYLOAD_CHECKOUT
  ? path.resolve(process.env.PAYLOAD_CHECKOUT)
  : path.join(compatDir, '.payload')

export const resultsDir = process.env.PAYLOAD_CHECKOUT
  ? path.join(payloadDir, '.results')
  : path.join(compatDir, '.results')

export const databasePrefix = process.env.PAYLOAD_CHECKOUT
  ? `compat_${Bun.hash(payloadDir).toString(36)}`
  : 'compat'

const stampFile = path.join(payloadDir, '.cargohold-installed')
const lockFile = path.join(compatDir, 'payload.lock')

const useBunWorkspaces = async () => {
  const manifestFile = path.join(payloadDir, 'package.json')
  const manifest = JSON.parse(await readFile(manifestFile, 'utf8'))
  const pnpm = YAML.parse(await readFile(path.join(payloadDir, 'pnpm-workspace.yaml'), 'utf8')) as {
    catalog: Record<string, string>
    overrides: Record<string, string>
    packages: string[]
  }
  manifest.workspaces = { packages: pnpm.packages, catalog: pnpm.catalog }
  manifest.overrides = pnpm.overrides
  await writeFile(manifestFile, JSON.stringify(manifest, null, 2) + '\n')
}

export const fetchPayload = async ({ updateLock = false } = {}) => {
  const stamp = `${pin.commit} ${Bun.hash(await readFile(lockFile).catch(() => ''))}`
  if (!updateLock && (await readFile(stampFile, 'utf8').catch(() => '')) === stamp) {
    return
  }

  if (!(await exists(path.join(payloadDir, '.git')))) {
    await mkdir(payloadDir, { recursive: true })
    await $`git init -q`.cwd(payloadDir)
    await $`git remote add origin ${pin.repository}`.cwd(payloadDir)
  }
  await rm(stampFile, { force: true })
  await $`git fetch -q --depth 1 origin ${pin.commit}`.cwd(payloadDir)
  await $`git checkout -q --force --detach ${pin.commit}`.cwd(payloadDir)

  const { version } = JSON.parse(await readFile(path.join(payloadDir, 'package.json'), 'utf8'))
  if (version !== pin.version) {
    throw new Error(`Commit ${pin.commit} is version ${version}, payload.json says ${pin.version}`)
  }

  await useBunWorkspaces()
  await rm(path.join(payloadDir, 'bun.lock'), { force: true })

  if (updateLock) {
    await $`bun install --ignore-scripts --lockfile-only`.cwd(payloadDir)
    await cp(path.join(payloadDir, 'bun.lock'), lockFile)
    return fetchPayload()
  }

  await cp(lockFile, path.join(payloadDir, 'bun.lock'))
  await $`bun install --ignore-scripts --frozen-lockfile`.cwd(payloadDir)
  await writeFile(stampFile, stamp)
}

export const installOverlay = async () => {
  const target = path.join(payloadDir, 'test/__cargohold')
  await rm(target, { force: true, recursive: true })
  await cp(path.join(compatDir, 'overlay'), target, { recursive: true })
}
