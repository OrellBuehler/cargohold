import { convertLexicalToHTML } from '../../../../compat/.payload/packages/richtext-lexical/src/exports/html/index.ts'
import { convertLexicalToHTMLAsync } from '../../../../compat/.payload/packages/richtext-lexical/src/exports/html-async/index.ts'
import { convertLexicalToPlaintext } from '../../../../compat/.payload/packages/richtext-lexical/src/exports/plaintext/index.ts'

console.error = () => {}
let seed = 11
const random = (max: number) => (seed = (seed * 48271) % 2147483647) % max
const pick = <T>(...list: T[]): T => list[random(list.length)]!
const many = (max: number, make: () => any) => Array.from({ length: random(max) + 1 }, make)

const words = () => pick('one', 'two words', 'a <b> & "c" \'d\'', '', 'ünï ✓', ' spaced ')
const layout = () => ({
  ...(random(3) ? {} : { format: pick<any>('center', 'end', 'justify', 'left', 'right', 'start', 'odd', '', 1) }),
  ...(random(3) ? {} : { indent: pick<any>(0, 1, 2, 1.5, '1', 'x', null) }),
  ...(random(4) ? {} : { direction: pick('ltr', 'rtl', 'up', null) }),
})
const text = () => ({ type: 'text', ...(random(20) ? { text: words() } : {}), format: pick<any>(0, 0, random(128), 1, 2, 'x', undefined) })
const url = () => pick<any>('https://a.b?c=1&d=2', '/a', '#x', '../a', 'javascript:alert(1)', 'mailto:a@b.c', ' TEL:1', 'a:', 'a"b', undefined, null, 'ftp://a.b', 'java\nscript:x')
const link = () => ({
  type: pick('link', 'link', 'autolink'),
  children: many(2, text),
  ...layout(),
  fields: {
    linkType: pick('custom', 'internal', undefined),
    url: url(),
    ...(random(2) ? { newTab: pick(true, false) } : {}),
    ...(random(3) ? { doc: { relationTo: 'a', value: 1, ...(random(3) ? { frontendURL: url() } : {}) } } : {}),
  },
})
const inline = () => pick(text, text, text, link, () => ({ type: 'linebreak' }), () => ({ type: 'tab', text: '\t' }), () => ({ type: 'inlineBlock', fields: { blockType: pick('mention', 'other'), name: words() } }))()
const file = () => ({
  id: 1, url: url(), filename: pick('a.png', 'a"b.pdf', undefined), mimeType: pick('image/png', 'application/pdf', 'image/png', undefined),
  ...(random(3) ? { width: 5, height: 6 } : {}),
  ...(random(3) ? { alt: words() } : {}),
  ...(random(2) ? { variants: pick<any>({}, null, { small: { width: 1, height: 2, mimeType: 'image/png', filesize: 3, filename: 'b', url: '/b?a&b' }, bad: { width: null }, big: { width: 10, height: 2, mimeType: 'image/"x', filesize: 3, filename: 'b', url: 'c' } }) } : {}),
})
const upload = () => ({ type: 'upload', relationTo: 'media', value: pick<any>(file, file, () => 1, () => null, () => 'a', () => undefined)(), ...(random(2) ? { fields: { alt: words() } } : {}), ...layout() })
const cell = () => ({
  type: 'tablecell', children: many(2, () => ({ type: 'paragraph', children: many(2, inline) })), headerState: pick<any>(0, 1, 2, 3, '1', undefined), ...layout(),
  backgroundColor: pick<any>(undefined, null, '#fff', '#ff', 'Red', 'red;x', 'rgb(1, 2, 3)', 'hsl(1deg 2% 3%)', 'rgb(1deg)', 'url(x)'),
  colSpan: pick<any>(undefined, 1, 2, '3'), rowSpan: pick<any>(undefined, 1, 3, null),
})
const list = (depth: number): any => ({
  type: 'list', listType: pick('bullet', 'check', 'number', 'odd'), tag: pick('ul', 'ol', 'dl'), ...layout(),
  children: many(3, () => ({ type: 'listitem', value: pick<any>(1, 2, 'a"b', undefined), ...(random(2) ? { checked: pick(true, false) } : {}), ...layout(), children: depth && !random(3) ? [list(depth - 1)] : many(2, inline) })),
})
const block = (): any => pick<any>(
  () => ({ type: 'paragraph', children: many(4, inline), ...layout() }),
  () => ({ type: 'paragraph', children: many(4, inline), ...layout() }),
  () => ({ type: 'paragraph', children: random(4) ? [] : undefined }),
  () => ({ type: 'heading', tag: pick('h1', 'h3', 'h6', 'h7', undefined), children: many(2, inline), ...layout() }),
  () => ({ type: 'quote', children: many(2, inline), ...layout() }),
  () => ({ type: 'horizontalrule' }),
  () => list(2),
  () => ({ type: 'table', children: many(2, () => ({ type: 'tablerow', children: many(2, cell), ...layout() })), ...layout() }),
  upload,
  () => ({ type: 'block', fields: { blockType: pick('banner', 'other'), title: words() } }),
  () => ({ type: 'unknown', children: many(2, inline) }),
  () => ({ type: 'relationship', relationTo: 'a', value: 1 }),
)()

const own = ({ defaultConverters }: any) => ({
  ...defaultConverters,
  blocks: { banner: ({ childIndex, node, parent }: any) => `<banner>${childIndex}${parent.type}${node.fields.title}</banner>` },
  heading: async ({ node, nodesToHTML, parent, providedCSSString, providedDirAttribute, providedStyleTag }: any) =>
    `<h9${providedDirAttribute}${providedStyleTag} css="${providedCSSString}">${parent.type}${(await nodesToHTML({ nodes: node.children })).join('|')}</h9>`,
  inlineBlocks: { mention: ({ node, parent }: any) => `@${node.fields.name}${parent.type}${parent.parent?.type}` },
  unknown: ({ node }: any) => `<unknown>${node.type}</unknown>`,
})
const files: Record<string, any> = { 1: { id: 1, url: '/one', filename: 'one.png', mimeType: 'image/png' } }
const populate: any = async ({ id }: any) => files[id]
const plaintext: any = {
  blocks: { banner: ({ childIndex, node }: any) => `[${childIndex}${node.fields.title}]` },
  link: ({ node, nodesToPlaintext }: any) => `(${nodesToPlaintext({ nodes: node.children }).join('')})`,
  linebreak: () => '',
}

const lines: string[] = []
for (let i = 0; i < 100; i++) {
  const data: any = JSON.parse(JSON.stringify({ root: { type: 'root', children: many(4, block) } }))
  const html = [
    convertLexicalToHTML({ data }),
    convertLexicalToHTML({ className: 'own', data, disableIndent: true }),
    convertLexicalToHTML({ data, disableContainer: true, disableTextAlign: true }),
    await convertLexicalToHTMLAsync({ converters: own, data, populate }),
  ].map((html) => html.replace(/[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}/g, 'uuid'))
  const text = [convertLexicalToPlaintext({ data }), convertLexicalToPlaintext({ converters: plaintext, data })]
  lines.push(JSON.stringify([data, html, text]))
}
await Bun.write(new URL('convert.jsonl', import.meta.url), lines.join('\n') + '\n')
