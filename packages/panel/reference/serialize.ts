import { Fragment, Suspense } from 'react'

import { describe } from './describe.ts'
import { nameOf } from './names.ts'

const providedInBrowser = new Set([
  'clientConfig',
  'clientField',
  'clientFieldSchemaMap',
  'collectionConfig',
  'cookies',
  'data',
  'fieldSchemaMap',
  'formState',
  'globalConfig',
  'i18n',
  'importMap',
  'initPageResult',
  'locale',
  'params',
  'payload',
  'preferences',
  'req',
  'searchParams',
  'server',
  'siblingData',
  'user',
  'value',
  'viewActions',
  'visibleEntities',
])

const propsForBrowser = ({ clientField, ...props }: any) =>
  Object.fromEntries(
    Object.entries(clientField ? { ...props, field: clientField } : props).filter(
      ([name]) => !providedInBrowser.has(name),
    ),
  )

const elementType = Symbol.for('react.transitional.element')
const memoType = Symbol.for('react.memo')
const forwardRefType = Symbol.for('react.forward_ref')
const clientReference = Symbol.for('react.client.reference')

export const notes = new Map<string, number>()

const note = (text: string) => notes.set(text, (notes.get(text) ?? 0) + 1)

const withKey = (key: null | string, value: any) => {
  if (key === null || value === null || value === undefined) {
    return value
  }
  if (value.$component && !value.key) {
    return { ...value, key }
  }
  return element('Fragment', key, { children: value })
}

const element = (name: string, key: null | string, props: any) => ({
  $component: name,
  ...(key === null ? {} : { key }),
  ...(props && Object.keys(props).length ? { props } : {}),
})

const serializeElement = async (
  { key, props, type }: { key: null | string; props: any; type: any },
  path: string[],
): Promise<any> => {
  if (typeof type === 'string') {
    if (!path.some((name) => name.startsWith('app:'))) {
      note(`<${type}> from ${path.filter((name) => /^[A-Z]/.test(name)).join(' > ')}`)
    }
    return element(type, key, await serialize(props, [...path, type]))
  }
  if (type === Fragment || type === Suspense) {
    return withKey(key, await serialize(props.children, path))
  }
  if (type.$$id) {
    const name = nameOf(type.$$id)
    const sent = type.$$typeof === clientReference ? props : propsForBrowser(props)
    return element(name, key, await serialize(sent, [...path, name]))
  }
  if (type.$$typeof === memoType) {
    return serializeElement({ key, props, type: type.type }, path)
  }
  const render = type.$$typeof === forwardRefType ? type.render : type
  if (typeof render !== 'function') {
    throw new Error(`Cannot render ${String(type)} in ${path.join(' > ')}`)
  }
  const known = describe.get(render)
  if (known) {
    const described = await known.describe(props)
    return described === null || described.$$typeof === elementType
      ? withKey(key, await serialize(described, [...path, known.name]))
      : element(`@cargohold/panel#${known.name}`, key, await serialize(described, [...path, known.name]))
  }
  return withKey(
    key,
    await serialize(await render(props), [...path, render.displayName ?? render.name ?? 'Anonymous']),
  )
}

export const serialize = async (input: any, path: string[] = []): Promise<any> => {
  const value = await input
  switch (typeof value) {
    case 'bigint':
      note(`bigint in ${path.join(' > ')}`)
      return Number(value)
    case 'function':
      if (value.$$id) {
        return { $reference: nameOf(value.$$id) }
      }
      note(`function in ${path.join(' > ')}`)
      return undefined
    case 'number':
      if (!Number.isFinite(value)) {
        note(`${value} in ${path.join(' > ')}`)
        return null
      }
      return value
    case 'object':
      break
    case 'symbol':
      return undefined
    default:
      return value
  }
  if (value === null) {
    return null
  }
  if (value.$$typeof === elementType) {
    return serializeElement(value, path)
  }
  if (Array.isArray(value)) {
    return Promise.all(value.map(async (item) => (await serialize(item, path)) ?? null))
  }
  if (value instanceof Date) {
    note(`date in ${path.join(' > ')}`)
    return value.toJSON()
  }
  if (typeof value.toJSON === 'function') {
    return value.toJSON()
  }
  if (value instanceof Map) {
    return { $map: await serialize(Object.fromEntries(value), path) }
  }
  if (value instanceof Set) {
    note(`set in ${path.join(' > ')}`)
    return serialize([...value], path)
  }
  return Object.fromEntries(
    (
      await Promise.all(
        Object.keys(value).filter((key) => key !== 'dateLabel').map(async (key) => [
          key.startsWith('$') ? `$${key}` : key,
          await serialize(value[key], [...path, key]),
        ]),
      )
    ).filter(([, item]) => item !== undefined),
  )
}
