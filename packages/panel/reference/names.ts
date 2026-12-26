import { existsSync, readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'

import { exportsOf, parse } from './exports.mjs'

const packagesDir = path.resolve(import.meta.dirname, '../../packages')

const packageNames = new Map<string, string>()

const pluginServerComponents = new Map<string, string>()

for (const folder of readdirSync(packagesDir)) {
  const manifestFile = path.join(packagesDir, folder, 'package.json')
  if (!existsSync(manifestFile)) {
    continue
  }
  const { name, exports = {} } = JSON.parse(readFileSync(manifestFile, 'utf8'))
  for (const [key, value] of Object.entries<any>(exports)) {
    const target = typeof value === 'string' ? value : value.import
    if (!target?.match(/^\.\/src\/.*\.tsx?$/) || key.includes('*') || (folder === 'ui' && key !== '.')) {
      continue
    }
    const file = path.join(packagesDir, folder, target)
    if (folder.startsWith('plugin-') && folder !== 'plugin-mcp' && key === './rsc' && existsSync(file)) {
      for (const [exportName, origin] of exportsOf(file)) {
        pluginServerComponents.set(`${name}/rsc#${exportName}`, origin)
      }
      continue
    }
    if (!existsSync(file) || !(parse(file).isClient || target.includes('client'))) {
      continue
    }
    const specifier = path.posix.join(name, key)
    for (const [exportName, origin] of exportsOf(file)) {
      const known = packageNames.get(origin)
      packageNames.set(`${file}#${exportName}`, `${specifier}#${exportName}`)
      if (!known) {
        packageNames.set(origin, `${specifier}#${exportName}`)
      }
    }
  }
}

const appNames = new Map<string, string>()

const appSources: Record<string, string> = {}

export const setAppNames = (importMap: Record<string, any>) => {
  for (const [name, component] of Object.entries(importMap)) {
    const source = process.env.CARGOHOLD_TESTAPP && pluginServerComponents.get(name)
    if (source) {
      appSources[name] = source
    }
    if (component?.$$id && !packageNames.has(component.$$id)) {
      appNames.set(component.$$id, name)
      appSources[name] = component.$$id
    }
  }
}

export const nameOf = (id: string): string => {
  const known = packageNames.get(id) ?? appNames.get(id)
  if (known) {
    return known
  }
  return `/${path.relative(path.resolve(packagesDir, '..'), id)}`
}

const included = ['richtext-lexical', 'ui'].map((folder) => `${path.join(packagesDir, folder)}/`)

export const appComponents = () => {
  const components = { ...appSources }
  for (const file of (globalThis as any).clientFiles as Set<string>) {
    if (!included.some((folder) => file.startsWith(folder))) {
      for (const name of exportsOf(file).keys()) {
        components[nameOf(`${file}#${name}`)] = `${file}#${name}`
      }
    }
  }
  return components
}
