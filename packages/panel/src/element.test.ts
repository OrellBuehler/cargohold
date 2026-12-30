import { expect, test } from 'bun:test'
import { Fragment, isValidElement } from 'react'

import { getComponent, setAppComponents } from './components.ts'
import { toReact } from './element.ts'

test('elements become React elements, also inside props', async () => {
  const element = await toReact<any>({
    $component: 'div',
    key: 'a',
    props: { children: ['text', { $component: 'Fragment', props: { children: null } }], id: 'b' },
  })
  expect(isValidElement(element)).toBe(true)
  expect(element).toMatchObject({ key: 'a', props: { id: 'b' }, type: 'div' })
  expect(element.props.children[0]).toBe('text')
  expect(element.props.children[1].type).toBe(Fragment)
})

test('components are found by package and export', async () => {
  const { TextField } = await import('@payloadcms/ui')
  const answer = await toReact<any>({
    cell: { $component: '@payloadcms/ui#TextField', props: { path: 'title' } },
    type: { $reference: '@payloadcms/ui#TextField' },
  })
  expect(answer.cell).toMatchObject({ props: { path: 'title' }, type: TextField })
  expect(answer.type).toBe(TextField)
})

test('a map keeps its keys', async () => {
  const map = await toReact<Map<string, any>>({ $map: { posts: { $component: 'b' } } })
  expect([...map.keys()]).toEqual(['posts'])
  expect(map.get('posts').type).toBe('b')
})

test('data that looks like an element stays data', async () => {
  const html = { __html: '<img src=x onerror=alert(1)>' }
  const answer = await toReact({
    value: { $$component: 'div', $$$map: 1, props: { dangerouslySetInnerHTML: html } },
  })
  expect(answer).toEqual({
    value: { $component: 'div', $$map: 1, props: { dangerouslySetInnerHTML: html } },
  })
})

test('a missing component leaves its place to the standard one', async () => {
  const { DefaultEditView } = await import('@payloadcms/ui')
  const missing = { $component: '/components/Own#default', props: { own: true } }
  const standard = { $component: '@payloadcms/ui#DefaultEditView', props: { viewType: 'document' } }
  const answer = await toReact<any>({
    customComponents: {
      Field: { $component: '@payloadcms/ui#WatchCondition', props: { children: missing } },
      Label: missing,
    },
    link: { ...missing, fallback: { href: '/api' } },
    list: { Component: { $reference: '/components/Own#default' } },
    provider: { ...missing, props: { children: { $component: 'b' } } },
    view: { ...missing, fallback: standard },
  })
  expect(Object.keys(answer.customComponents)).toEqual([])
  expect(answer.link).toEqual({ href: '/api' })
  expect(Object.keys(answer.list)).toEqual([])
  expect(answer.provider.type).toBe('b')
  expect(answer.view).toMatchObject({ props: { viewType: 'document' }, type: DefaultEditView })
})

test('a component of the app is used instead of the standard one', async () => {
  const Own = () => null
  setAppComponents({ '/components/Own#default': async () => Own })
  const view = await toReact<any>({
    $component: '/components/Own#default',
    fallback: { $component: '@payloadcms/richtext-lexical/client#RichTextField' },
  })
  setAppComponents({})
  expect(view.type).toBe(Own)
  expect(getComponent('@payloadcms/richtext-lexical/client#RichTextField')).toBeUndefined()
})
