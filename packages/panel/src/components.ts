import type { ComponentType } from 'react'

import * as ui from '@payloadcms/ui'

import { DocumentInfoProvider } from './server/DocumentInfoProvider.tsx'
import * as panel from './server/index.ts'

type Component = ComponentType<any>
type Module = Record<string, unknown>

const packages: Record<string, () => Promise<Module>> = {
  '@payloadcms/richtext-lexical/client': () => import('@payloadcms/richtext-lexical/client'),
}

const modules = new Map<string, Module>([
  ['@cargohold/panel', panel],
  ['@payloadcms/ui', { ...ui, DocumentInfoProvider }],
])

const appComponents = new Map<string, Component>()
let appLoaders: Record<string, () => Promise<unknown>> = {}

export const setAppComponents = (loaders: typeof appLoaders) => {
  appLoaders = loaders
}

const split = (name: string): [string, string] => {
  const index = name.lastIndexOf('#')
  return [name.slice(0, index), name.slice(index + 1)]
}

export const getComponent = (name: string): Component | undefined => {
  const [path, exportName] = split(name)
  return appComponents.get(name) ?? (modules.get(path)?.[exportName] as Component | undefined)
}

export const hasComponent = (name: string) => name in appLoaders || getComponent(name) !== undefined

export const loadComponents = async (names: Iterable<string>) => {
  await Promise.all(
    [...names].map(async (name) => {
      if (appLoaders[name]) {
        if (!appComponents.has(name)) {
          appComponents.set(name, (await appLoaders[name]()) as Component)
        }
        return
      }
      const [path] = split(name)
      if (!modules.has(path) && packages[path]) {
        modules.set(path, await packages[path]())
      }
    }),
  )
}
