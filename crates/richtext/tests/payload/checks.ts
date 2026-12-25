import { initI18n } from '../../../../compat/.payload/packages/translations/src/exports/index.ts'
import { buildConfig } from '../../../../compat/.payload/packages/payload/src/index.ts'
import {
  BlocksFeature,
  HeadingFeature,
  lexicalEditor,
  LinkFeature,
  TableFeature,
  UploadFeature,
} from '../../../../compat/.payload/packages/richtext-lexical/src/index.ts'

const every = {
  slug: 'every',
  fields: [
    { name: 'title', type: 'text', maxLength: 5, required: true },
    { name: 'count', type: 'number', max: 3, min: 1 },
    { name: 'kind', type: 'select', defaultValue: 'a', options: ['a', 'b'], required: true },
    { name: 'on', type: 'checkbox', required: true, defaultValue: true },
    { name: 'secret', type: 'text', hidden: true, required: true },
    { name: 'closed', type: 'text', access: { read: () => false }, required: true },
    { name: 'gone', type: 'text', admin: { disabled: true }, required: true },
    { name: 'mostlyGone', type: 'text', admin: { disabled: { column: true } }, required: true, defaultValue: 'x' },
    { name: 'more', type: 'text', admin: { condition: (_: any, own: any) => own?.kind === 'b' }, required: true },
    { type: 'row', fields: [{ name: 'inRow', type: 'text', defaultValue: 'x', required: true }] },
    { type: 'collapsible', label: 'c', fields: [{ type: 'row', fields: [{ name: 'deep', type: 'text', maxLength: 2 }] }] },
    { name: 'group', type: 'group', fields: [
      { name: 'must', type: 'text', defaultValue: 'x', required: true },
      { name: 'same', type: 'text', validate: (value: any, { blockData, siblingData }: any) => !value || value === siblingData.must + blockData.title || 'no' },
    ] },
    { name: 'rows', type: 'array', maxRows: 2, fields: [
      { name: 'must', type: 'text', required: true },
      { name: 'inner', type: 'array', fields: [{ name: 'short', type: 'text', maxLength: 1 }] },
    ] },
    { type: 'tabs', tabs: [
      { name: 'tab', fields: [{ name: 'must', type: 'text', defaultValue: 'x', required: true }] },
      { label: 'open', fields: [{ name: 'inTab', type: 'text', maxLength: 2 }] },
    ] },
    { name: 'parts', type: 'blocks', blocks: [
      { slug: 'part', fields: [{ name: 'must', type: 'text', required: true }] },
      { slug: 'other', fields: [] },
    ], filterOptions: ({ siblingData }: any) => (siblingData.title === 'some' ? ['part'] : true) },
    { name: 'person', type: 'relationship', relationTo: 'people' },
    { name: 'people', type: 'relationship', hasMany: true, maxRows: 1, relationTo: ['people', 'media'] },
    { name: 'text', type: 'richText', editor: lexicalEditor({ features: [HeadingFeature({ enabledHeadingSizes: ['h3'] })] }) },
    { name: 'thrown', type: 'text', validate: (value: any) => { if (value) throw new Error('x'); return true } },
    { name: 'matches', type: 'text', validate: (value: any, { data }: any) => !value || value === data.name || 'no' },
  ],
}

const config = await buildConfig({
  secret: 'secret',
  telemetry: false,
  db: { defaultIDType: 'number', init: () => ({}) } as any,
  editor: lexicalEditor(),
  collections: [
    { slug: 'people', fields: [{ name: 'name', type: 'text' }] },
    { slug: 'secrets', admin: { enableRichTextLink: false, enableRichTextRelationship: false }, fields: [{ name: 'name', type: 'text' }] },
    { slug: 'media', upload: true, fields: [{ name: 'alt', type: 'text' }] },
    { slug: 'files', upload: true, fields: [{ name: 'id', type: 'text' }] },
    { slug: 'posts', fields: [
      { name: 'name', type: 'text' },
      { name: 'plain', type: 'richText' },
      { name: 'needed', type: 'richText', required: true },
      { name: 'rich', type: 'richText', editor: lexicalEditor({ features: ({ defaultFeatures }) => [
        ...defaultFeatures,
        HeadingFeature({ enabledHeadingSizes: ['h4', 'h2'] }),
        TableFeature(),
        LinkFeature({ fields: ({ defaultFields }) => [...defaultFields, { name: 'rel', type: 'select', options: ['a', 'b'], required: true }] }),
        UploadFeature({ collections: { media: { fields: [{ name: 'alt', type: 'text', required: true }] } } }),
        BlocksFeature({ blocks: [every as any], inlineBlocks: [{ slug: 'mention', fields: [{ name: 'who', type: 'text', required: true }] }] }),
      ] }) },
    ] },
  ],
})
const collections = Object.fromEntries(config.collections.map((c) => [c.slug, { config: c, customIDType: c.slug === 'files' ? 'text' : undefined }]))
const payload: any = { config, blocks: {}, collections, db: { defaultIDType: 'number' }, logger: { error() {} } }
const i18n = await initI18n({ config: config.i18n, context: 'api', language: 'en' })
const posts = config.collections.find((c) => c.slug === 'posts')!

const text = (value: string) => ({ type: 'text', text: value })
const paragraph = (...children: any[]) => ({ type: 'paragraph', children })
const link = (fields: any, type = 'link') => ({ type, id: 'a', children: [text('a')], fields })
const block = (fields: any) => ({ type: 'block', fields: { id: 'a', blockType: 'every', title: 'one', ...fields } })
const cell = (fields: any) => ({ type: 'table', children: [{ type: 'tablerow', children: [{ type: 'tablecell', headerState: 0, children: [], ...fields }] }] })

const nodes: any[] = [
  paragraph(),
  paragraph(text('a')),
  { type: 'unknown' },
  { type: 'heading', tag: 'h1', children: [] },
  { type: 'heading', tag: 'h2', children: [] },
  { type: 'heading', children: [] },
  { type: 'quote', children: [{ type: 'heading', tag: 'h9' }] },
  { type: 'list', tag: 'ul', children: [{ type: 'listitem', value: 1, children: [] }] },
  { type: 'list', tag: 'dl', children: [] },
  { type: 'list', tag: 'ol', children: [{ type: 'listitem', value: '1' }] },
  { type: 'list', tag: 'ol', children: [{ type: 'listitem' }] },
  cell({}),
  cell({ headerState: '1' }),
  cell({ headerState: 1.5 }),
  cell({ colSpan: 2, rowSpan: null }),
  cell({ colSpan: 1.5, rowSpan: 'a' }),
  cell({ rowSpan: 'a' }),
  { type: 'relationship', relationTo: 'people', value: 1 },
  { type: 'relationship', relationTo: 'people', value: 'a' },
  { type: 'relationship', relationTo: 'secrets', value: 1 },
  { type: 'relationship', relationTo: 'media', value: 1 },
  { type: 'relationship', value: 1 },
  { type: 'upload', relationTo: 'media', value: 1, fields: { alt: 'a' } },
  { type: 'upload', relationTo: 'media', value: { id: 1 }, fields: { alt: 'a' } },
  { type: 'upload', relationTo: 'media', value: 1, fields: {} },
  { type: 'upload', relationTo: 'media', value: 1 },
  { type: 'upload', relationTo: 'media', value: 'a', fields: { alt: 'a' } },
  { type: 'upload', relationTo: 'media', fields: { alt: 'a' } },
  { type: 'upload', relationTo: 'files', value: 'a' },
  { type: 'upload', relationTo: 'files', value: 1 },
  { type: 'upload', relationTo: 'people', value: 1 },
  link({ linkType: 'custom', url: 'https://example.com', rel: 'a' }),
  link({ url: 'https://example.com', rel: 'a' }),
  link({ linkType: 'custom', url: 'some url', rel: 'a' }),
  link({ linkType: 'custom', rel: 'a' }),
  link({ linkType: 'custom', url: '/a', rel: 'c' }),
  link({ linkType: 'internal', rel: 'a' }),
  link({ linkType: 'internal', doc: { relationTo: 'people', value: 1 }, rel: 'a' }),
  link({ linkType: 'internal', doc: { relationTo: 'secrets', value: 1 }, rel: 'a' }),
  link({ linkType: 'internal', doc: { relationTo: 'people', value: 'x' }, rel: 'a' }),
  link({ linkType: 'other', url: 'a', rel: 'a' }),
  link(undefined),
  link({ linkType: 'custom', url: 'a b' }, 'autolink'),
  { type: 'inlineBlock', fields: { id: 'a', blockType: 'mention', who: 'a' } },
  { type: 'inlineBlock', fields: { id: 'a', blockType: 'mention' } },
  { type: 'inlineBlock', fields: { id: 'a', blockType: 'every' } },
  { type: 'block', fields: { id: 'a', blockType: 'mention' } },
  { type: 'block', fields: { id: 'a', blockType: 'every' } },
  { type: 'block', fields: { id: 'a' } },
  block({}),
  block({ title: 'too long' }),
  block({ title: 'too long', count: 9 }),
  block({ count: '2' }),
  block({ kind: null }),
  block({ kind: 'c' }),
  block({ kind: 'b' }),
  block({ kind: 'b', more: 'a' }),
  block({ on: null }),
  block({ mostlyGone: '' }),
  block({ inRow: null, deep: 'long', inTab: 'long' }),
  block({ group: { must: null } }),
  block({ group: { must: 'a', same: 'aone' } }),
  block({ group: { same: 'xone' } }),
  block({ group: { same: 'x' } }),
  block({ group: 'a' }),
  block({ rows: [{ must: 'a' }, {}] }),
  block({ rows: [{ must: 'a' }, { inner: [{ short: 'a' }, { short: 'long' }] }, {}], title: '' }),
  block({ rows: [] }),
  block({ tab: { must: null } }),
  block({ parts: [{ blockType: 'part', must: 'a' }, { blockType: 'part' }] }),
  block({ parts: [{ blockType: 'other' }, { blockType: 'part' }], title: 'some' }),
  block({ parts: [{ blockType: 'other' }], title: 'some' }),
  block({ person: 1 }),
  block({ person: 'x' }),
  block({ people: [{ relationTo: 'people', value: 1 }, { relationTo: 'media', value: 1 }] }),
  block({ people: [{ relationTo: 'people', value: 'x' }] }),
  block({ text: { root: { type: 'root', children: [{ type: 'heading', tag: 'h2' }] } } }),
  block({ text: { root: { type: 'root', children: [{ type: 'heading', tag: 'h3' }] } } }),
  block({ thrown: 'a' }),
  block({ matches: 'Ann' }),
  block({ matches: 'Bob' }),
  block({ title: null, count: 9, kind: 'c', group: { must: null }, rows: [{}], parts: [{ blockType: 'part' }], person: 'x', deep: 'long', inTab: 'long' }),
]
const values: any[] = [
  null,
  {},
  { root: null },
  { root: { children: [] } },
  { root: { children: [paragraph(text(''))] } },
  { root: { children: [paragraph({ type: 'linebreak' })] } },
  { root: { children: [paragraph(), paragraph()] } },
  { root: { children: [{ type: 'heading', tag: 'h1' }] } },
  { root: { children: [{ type: 'paragraph' }] } },
]

const lines: string[] = []
const check = async (name: string, value: any) => {
  const field: any = posts.fields.find((field: any) => field.name === name)
  const stored = structuredClone(value)
  const options = {
    ...field, collectionSlug: 'posts', data: { name: 'Ann' }, event: 'submit', id: 5, operation: 'create', overrideAccess: false, path: [name],
    preferences: { fields: {} }, siblingData: { name: 'Ann' },
    req: { context: {}, i18n, locale: null, payload, t: i18n.t, user: null },
  }
  const answer = await Promise.resolve(field.editor.validate(stored, options)).catch(() => null)
  lines.push(JSON.stringify([name, value, answer, answer === true ? stored : null]))
}
for (const value of values) {
  await check('plain', value)
  await check('needed', value)
}
for (const node of nodes) {
  await check('rich', { root: { type: 'root', children: [node] } })
}
await Bun.write(new URL('checks.jsonl', import.meta.url), lines.join('\n') + '\n')
process.exit()
