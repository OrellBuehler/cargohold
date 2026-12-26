import { buildConfig } from '../../../../compat/.payload/packages/payload/src/index.ts'
import {
  BlocksFeature,
  BoldFeature,
  convertLexicalToMarkdown,
  convertMarkdownToLexical,
  editorConfigFactory,
  HeadingFeature,
  InlineCodeFeature,
  lexicalEditor,
  OrderedListFeature,
  TableFeature,
} from '../../../../compat/.payload/packages/richtext-lexical/src/index.ts'
import { PostsCollection } from '../../../../compat/.payload/test/lexical-mdx/collections/Posts/index.ts'
import { defaultTests } from '../../../../compat/.payload/test/lexical-mdx/tests/default.test.ts'
import { codeTest1 } from '../../../../compat/.payload/test/lexical-mdx/tests/code1.test.ts'
import { restExamplesTest1 } from '../../../../compat/.payload/test/lexical-mdx/tests/restExamples.test.ts'
import { restExamplesTest2 } from '../../../../compat/.payload/test/lexical-mdx/tests/restExamples2.test.ts'

let hasFailed = false
console.error = () => { hasFailed = true }
console.warn = () => {}
let seed = Number(process.env.SEED ?? 5)
const random = (max: number) => (seed = (seed * 48271) % 2147483647) % max
const pick = <T>(...list: T[]): T => list[random(list.length)]!
const many = (max: number, make: () => any) => Array.from({ length: random(max) + 1 }, make)

const blocks = (PostsCollection.fields as any[]).find((field) => field.name === 'richText').editor
const config = await buildConfig({
  secret: 'secret',
  telemetry: false,
  db: { defaultIDType: 'number', init: () => ({}) } as any,
  editor: lexicalEditor(),
  collections: [
    { slug: 'media', upload: true, fields: [] },
    { slug: 'posts', fields: [{ name: 'rich', type: 'richText', editor: blocks }] },
  ],
})
const posts = config.collections.find((c) => c.slug === 'posts')!
const editors = [
  editorConfigFactory.fromField({ field: posts.fields.find((f: any) => f.name === 'rich') as any }),
  editorConfigFactory.fromFeatures({ config, features: [BoldFeature(), InlineCodeFeature(), HeadingFeature({ enabledHeadingSizes: ['h4', 'h2'] }), OrderedListFeature()] }),
]

const clean = (value: any): any =>
  JSON.parse(JSON.stringify(value, (key, own) => (key === 'id' && /^[0-9a-f]{24}$/.test(own) ? undefined : own)))
const attempt = (run: () => any) => {
  try {
    return clean(run())
  } catch {
    return { error: true }
  }
}
const write = (state: any, editorConfig: any) => attempt(() => convertLexicalToMarkdown({ data: state, editorConfig }))

const word = () => pick('one', 'two words', 'a_b_c', 'x', 'ünï ✓', '😀', '1. y', '#', '&amp;', '&#65;', '<b>', '\\*', '[x]', '(y)', 'a  b', '\t')
const mark = () => pick('*', '**', '***', '_', '__', '___', '~~', '`', '``', '==', '\\', ' ')
const url = () => pick('https://a.b', '/a', 'a(b)', 'a b', '#x', 'https://a.b/c?d=1&e=2', '')
const span = (): string =>
  pick<any>(
    word,
    word,
    word,
    () => { const m = mark(); return m + word() + m },
    () => { const m = mark(); return m + span() + ' ' + span() + m },
    () => mark() + word(),
    () => `[${span()}](${url()}${pick('', '', ' "title"', ' "a\\"b"')})`,
    () => `![${word()}](${url()})`,
    () => `<InlineCode>${word()}</InlineCode>`,
    () => `\`${span()}\``,
  )()
const line = () => many(4, span).join(pick('', ' ', ' ', ', '))
const indent = () => pick('', '', '', ' ', '  ', '   ', '    ', '      ', '        ', '\t', '\t\t')
const item = () => indent() + pick('- ', '- ', '* ', '+ ', '1. ', '2. ', '10. ', '- [ ] ', '- [x] ', '* [X] ', '[ ] ') + pick(line, word, () => '')()
const row = () => '|' + many(3, () => pick(' ', '') + pick(word, span)() + pick(' ', '')).join('|') + '|' + pick('', ' ')
const chunk = (): string =>
  pick<any>(
    line,
    line,
    () => many(2, line).join('\n'),
    () => many(2, line).join(pick('  \n', '\\\n', '\n')),
    () => '#'.repeat(random(7) + 1) + pick(' ', ' ', '') + line(),
    () => many(3, () => '> ' + line()).join('\n'),
    () => many(5, item).join('\n'),
    () => many(5, item).join('\n'),
    () => many(5, item).join(pick('\n\n', '\n')),
    () => [row(), pick('| --- | --- |', '|---|', '| :-: | - |', '| a |'), ...many(3, row)].join('\n'),
    () => many(3, row).join('\n'),
    () => pick('---', '---  ', '----', '--- a'),
    () => pick('![media:1]()', '![media:abc]()', '![media:1]() after', 'before ![files:2]()'),
    () => '```' + pick('', 'ts', 'ts x', 'ts=1') + '\n' + many(3, () => pick('', ' ', '  ') + pick(word, () => '')()).join('\n') + '\n```',
    () => '```' + word() + '```',
    () => `<Banner${pick('', ' type="info"', " type='a' other={4}", ' type={`x`}')}>\n${many(2, () => pick('  ', '') + pick(line, item)()).join('\n')}\n</Banner>`,
    () => `<Banner>${pick(' ', '')}${word()}</Banner>`,
    () => `${pick('', 'before ', '**b** ', '- c ')}<TextContainer>${word()}</TextContainer>`,
    () => `<${pick('TextContainer', 'TextContainerNoTrim')}>\n${many(3, () => pick('', '  ', '    ') + word()).join('\n')}\n</${pick('TextContainer', 'TextContainerNoTrim')}>`,
    () => `<PackageInstallOptions ${pick('global', 'update packageId="a"', 'someObject={{a: 1, "b": [1, \'x\', {c: null}], d: true}}', 'someObject={[1, -2.5, "it\'s"]} uniqueId=x')} />`,
    () => '',
  )()

const states: string[] = []
const texts: string[] = [
  ...[...defaultTests, codeTest1, restExamplesTest1, restExamplesTest2].map((test: any) => test.input),
  ...Array.from({ length: Number(process.env.COUNT ?? 220) }, () => many(4, chunk).join(pick('\n', '\n\n', '\n\n', '\n\n\n'))),
]
const lines: string[] = []
for (const markdown of texts) {
  const editor = lines.length % 5 === 4 ? 1 : 0
  hasFailed = false
  const state = attempt(() => convertMarkdownToLexical({ editorConfig: editors[editor]!, markdown }))
  const isLost = hasFailed || state.error
  const back = isLost ? null : write(state, editors[editor])
  lines.push(JSON.stringify({ editor, markdown, state: isLost ? null : state, back: back?.error ? null : back }))
}

const text = () => ({ type: 'text', version: 1, detail: 0, mode: 'normal', style: '', text: pick(word, line, () => ' a ', () => '  ', () => '', () => 'a*b_c`d~e\\f<g>&#h[i]', () => '``x`')(), format: pick(0, 0, 0, 1, 2, 3, 4, 5, 8, 16, 17, 20, 7, 64) })
const element = (type: string, children: any[], more = {}) => ({ type, version: 1, children, direction: null, format: '', indent: 0, ...more })
const link = () =>
  element(pick('link', 'link', 'autolink'), many(2, text), {
    fields: pick<any>(
      { linkType: 'custom', url: pick<any>('https://a.b/(c)', '/a', 'javascript:alert(1)', 'a b', null, undefined) },
      { linkType: 'internal', doc: { relationTo: 'a', value: 1 } },
      { linkType: 'internal', doc: { relationTo: 'a', value: 1, frontendURL: pick<any>('/a', null) } },
    ),
  })
const inline = (): any =>
  pick<any>(text, text, text, link, () => ({ type: 'linebreak', version: 1 }), () => ({ type: 'linebreak', version: 1, $: { mdHardLineBreak: pick('\\', '  ', 'x') } }), () => ({ type: 'tab', version: 1, text: '\t', detail: 2, format: 0, mode: 'normal', style: '' }), () => ({ type: 'inlineBlock', version: 1, fields: { id: 'a', blockType: pick('InlineCode', 'inlinecode'), code: word() } }))()
const list = (depth: number): any => {
  const listType = pick('bullet', 'check', 'number')
  return element('list', many(3, () => element('listitem', depth && !random(3) ? [list(depth - 1)] : many(2, inline), { value: 1, checked: pick(true, false) })), {
    listType, tag: listType === 'number' ? 'ol' : 'ul', start: pick(1, 1, 3), ...(random(2) ? { $: { mdListMarker: pick('-', '*', 'x') } } : {}),
  })
}
const node = (): any =>
  pick<any>(
    () => element('paragraph', many(4, inline)),
    () => element('paragraph', many(4, inline)),
    () => element('paragraph', []),
    () => element('paragraph', [{ ...text(), text: '  ', format: 0 }]),
    () => element('heading', many(3, inline), { tag: pick('h1', 'h2', 'h6') }),
    () => element('quote', many(3, inline)),
    () => list(2),
    () => ({ type: 'horizontalrule', version: 1 }),
    () => ({ type: 'upload', version: 3, id: 'a', format: '', relationTo: 'media', fields: pick<any>({}, { alt: 'own' }), value: pick<any>(1, 'a', { id: 1 }, { id: 1, url: '/a.png', alt: 'alt', mimeType: 'image/png' }, { id: 1, url: '/a.pdf', filename: pick('a.pdf', undefined), mimeType: 'application/pdf' }, { id: 1, url: '/a', filename: 'a' }) }),
    () => ({ type: 'relationship', version: 2, format: '', relationTo: 'posts', value: pick<any>(1, 'a', { id: 3 }) }),
    () => element('table', many(3, () => element('tablerow', many(2, () => element('tablecell', many(2, () => pick(() => element('paragraph', many(2, inline)), () => list(1))()), { headerState: pick(0, 1, 2, 3), colSpan: 1, rowSpan: 1 })))), { colWidths: [] }),
    () => ({ type: 'block', version: 2, format: '', fields: pick<any>(
      () => ({ id: 'a', blockType: 'TextContainer', text: pick(word(), 'a\nb', 'a\n\n  b\n', '') }),
      () => ({ id: 'a', blockType: 'TextContainerNoTrim', text: pick(word(), 'a\nb\n') }),
      () => ({ id: 'a', blockType: 'Code', language: pick('ts', ''), code: pick(word(), 'a\nb', '') }),
      () => ({ id: 'a', blockType: 'PackageInstallOptions', packageId: pick('a"b', ''), global: pick(true, false), someObject: pick<any>(1.5, 'x', [1, "it's"], { a: "it's", b: [null] }, null) }),
      () => ({ id: 'a', blockType: 'Banner', type: pick('info', undefined), content: { root: element('root', many(2, () => element('paragraph', many(3, inline)))) } }),
    )() }),
  )()
for (let i = 0; i < Number(process.env.COUNT ?? 220); i++) {
  const state = clean({ root: element('root', many(4, node)) })
  states.push(JSON.stringify({ state, markdown: write(state, editors[0]) }))
}
const plain = (more: any) => ({ type: 'text', text: 'a', ...more })
const loose: any[] = [
  ...['h9', 'h0', 'h', 'x', 1, null, undefined].map((tag) => element('heading', [plain({})], { tag })),
  ...['bullet', 'ul', 'ol', 'x', null, undefined].map((listType) => element('list', [element('listitem', [plain({})])], { listType })),
  ...[true, 'true', 1, null, undefined].map((checked) => element('list', [element('listitem', [plain({})], { checked })], { listType: 'check' })),
  ...['3', '3.5', ' 3', 'x', null, 0].map((start) => element('list', [element('listitem', [plain({})])], { listType: 'number', start })),
  ...['bold', 'italic', 'code', 'strikethrough', 'underline', '1', '3', 'x', null, true].map((format) => element('paragraph', [plain({ format }), plain({})])),
  ...[{ mode: 'x' }, { mode: 'token' }, { detail: 'unmergeable' }, { detail: 2 }, { detail: '2' }, { style: null }, { format: 0 }, { text: 1 }, { text: null }].map((more) => element('paragraph', [plain({ format: 1, ...more }), plain({ format: 1 })])),
  ...['1', 'x', true, 1].map((headerState) => element('table', [element('tablerow', [element('tablecell', [element('paragraph', [plain({})])], { headerState })])])),
  ...[null, undefined, [], [1], true].flatMap((value) => [{ type: 'relationship', relationTo: 'posts', value }, { type: 'upload', relationTo: 'media', value }]),
]
for (const own of loose) {
  const state = clean({ root: element('root', [own]) })
  states.push(JSON.stringify({ state, markdown: write(state, editors[0]) }))
}
await Bun.write(process.env.OUT ?? 'markdown.jsonl', lines.join('\n') + '\n')
await Bun.write((process.env.OUT ?? 'markdown.jsonl').replace('markdown', 'to_markdown'), states.join('\n') + '\n')
process.exit()
