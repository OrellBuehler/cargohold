import { expect, test } from 'bun:test'
import { Fragment, isValidElement } from 'react'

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
