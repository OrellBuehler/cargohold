import { createElement, Fragment } from 'react'

import { getComponent, hasComponent, loadComponents } from './components.ts'

type Rendered = {
  $component: string
  fallback?: unknown
  key?: null | string
  props?: Record<string, unknown>
}

type Reference = { $reference: string }

const conditionName = '@payloadcms/ui#WatchCondition'

const isRendered = (value: object): value is Rendered => '$component' in value

const isReference = (value: object): value is Reference => '$reference' in value

const isMap = (value: object): value is { $map: object } => '$map' in value

const collectNames = (value: unknown, names: Set<string>) => {
  if (value === null || typeof value !== 'object') {
    return
  }
  if (!Array.isArray(value)) {
    const name = isRendered(value) ? value.$component : isReference(value) ? value.$reference : ''
    if (name.includes('#')) {
      names.add(name)
    }
    if (isRendered(value) && hasComponent(name)) {
      collectNames(value.props, names)
      return
    }
  }
  for (const item of Object.values(value)) {
    collectNames(item, names)
  }
}

const find = (name: string) => {
  const component = getComponent(name)
  if (!component) {
    console.error(`The panel has no component ${name}`)
  }
  return component
}

const build = (value: unknown): unknown => {
  if (value === null || typeof value !== 'object') {
    return value
  }
  if (Array.isArray(value)) {
    return value.map(build)
  }
  if (isReference(value)) {
    return find(value.$reference)
  }
  if (isMap(value)) {
    return new Map(Object.entries(buildAll(value.$map)))
  }
  if (!isRendered(value)) {
    return buildAll(value)
  }
  const { $component: name, fallback, key, props = {} } = value
  const type = name === 'Fragment' ? Fragment : name.includes('#') ? find(name) : name
  const all = buildAll(props)
  if (!type) {
    return fallback === undefined ? all.children : build(fallback)
  }
  if (name === conditionName && all.children === undefined) {
    return undefined
  }
  const element = createElement(type, key === null || key === undefined ? all : { ...all, key })
  const { _store: store } = element as { _store?: { validated: number } }
  if (store) {
    store.validated = 1
  }
  return element
}

const buildAll = (value: object) => {
  const result: Record<string, unknown> = {}
  for (const [key, item] of Object.entries(value)) {
    const built = build(item)
    if (key !== '__proto__' && built !== undefined) {
      result[key.startsWith('$$') ? key.slice(1) : key] = built
    }
  }
  return result
}

export const toReact = async <T>(value: unknown): Promise<T> => {
  const names = new Set<string>()
  collectNames(value, names)
  await loadComponents(names)
  return build(value) as T
}
