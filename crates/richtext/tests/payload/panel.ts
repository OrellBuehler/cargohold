import { buildConfig } from '../../../../compat/.payload/packages/payload/src/index.ts'
import {
  AlignFeature,
  BlockquoteFeature,
  BlocksFeature,
  FixedToolbarFeature,
  HeadingFeature,
  IndentFeature,
  lexicalEditor,
  LinkFeature,
  RelationshipFeature,
  TableFeature,
  TextStateFeature,
  UploadFeature,
} from '../../../../compat/.payload/packages/richtext-lexical/src/index.ts'
import { translations } from '../../../../compat/.payload/packages/translations/src/exports/all.ts'

const text = (name: string, more = {}) => ({ name, type: 'text', ...more }) as any
const rich = (name: string, editor?: any) => ({ name, type: 'richText', editor: editor && lexicalEditor(editor) }) as any
const more = (features: any[]) => ({ features: ({ defaultFeatures }: any) => [...defaultFeatures, ...features] })
const banner = {
  slug: 'banner',
  admin: { components: { Block: '/Banner#Banner', Label: '/Banner#Label' } },
  fields: [text('title'), rich('inside', { features: [HeadingFeature()] })],
}
const mention = { slug: 'mention', fields: [{ name: 'person', type: 'relationship', relationTo: 'posts' }] } as any

const config = await buildConfig({
  secret: 'secret',
  telemetry: false,
  db: { defaultIDType: 'number', init: () => ({}) } as any,
  editor: lexicalEditor(),
  i18n: { supportedLanguages: Object.fromEntries(['en', 'de', 'zh', 'my'].map((name) => [name, translations[name as 'en']])) },
  blocks: [{ slug: 'shared', fields: [text('name'), { type: 'row', fields: [text('inRow')] }] }],
  collections: [
    { slug: 'media', upload: true, fields: [text('alt')] },
    { slug: 'hidden', admin: { enableRichTextRelationship: false, enableRichTextLink: false }, fields: [] },
    {
      slug: 'posts',
      fields: [
        rich('plain'),
        rich('empty', { features: [] }),
        rich('blocks', more([BlocksFeature({ blocks: [banner, 'shared' as any], inlineBlocks: [mention] })])),
        rich('noBlocks', { features: [BlocksFeature({})] }),
        rich('link', { features: [LinkFeature({ disableAutoLinks: 'creationOnly', enabledCollections: ['posts'] }), AlignFeature()] }),
        rich('ownLink', { features: [LinkFeature({ disabledCollections: ['posts'], fields: [text('rel'), text('url', { defaultValue: '/' })] })] }),
        rich('upload', { features: [UploadFeature({ collections: { media: { fields: [text('caption')] } } })] }),
        rich('uploads', { features: [UploadFeature({ collections: { media: { fields: [] } }, disabledCollections: ['media'] })] }),
        rich('relation', { features: [RelationshipFeature({ disabledCollections: ['posts'] }), BlockquoteFeature()] }),
        rich('sizes', { features: [HeadingFeature({ enabledHeadingSizes: ['h3', 'h1'] }), IndentFeature({ disabledNodes: ['quote'], disableTabNode: true })] }),
        rich('table', { features: [TableFeature(), FixedToolbarFeature({ applyToFocusedEditor: true }), TextStateFeature({ state: { color: { red: { css: { color: 'red' }, label: 'Red' } } } })] }),
        rich('admin', { admin: { hideGutter: true, hideAddBlockButton: false, placeholder: 'Write' }, lexical: { namespace: 'own' }, views: '/views#views' }),
      ],
    },
  ],
})

const shape = (field: any): any => [
  field.type,
  field.name,
  field.admin?.components,
  field.fields?.map(shape),
  field.blocks?.map((block: any) => [block.slug, block.fields.map(shape)]),
]
const fields = config.collections.find((one) => one.slug === 'posts')!.fields.filter((field: any) => field.type === 'richText')
const lines = fields.map(({ name, editor }: any) => {
  const features = [...editor.editorConfig.resolvedFeatureMap].sort(([, a]: any, [, b]: any) => a.order - b.order)
  const schemas = new Map()
  editor.generateSchemaMap({ config, i18n: {}, schemaMap: schemas, schemaPath: '' })
  return {
    name,
    admin: editor.FieldComponent.serverProps.admin,
    config: editor.editorConfig.lexical?.namespace === 'lexical' ? undefined : editor.editorConfig.lexical,
    views: editor.FieldComponent.serverProps.views,
    features: features.map(([key, feature]: any) => {
      const own = feature.generateSchemaMap?.({ config, i18n: {}, props: feature.sanitizedServerFeatureProps, schemaMap: new Map(), schemaPath: '' })
      return {
        key,
        client: feature.ClientFeature,
        props: feature.clientFeatureProps ?? {},
        schemas: feature.generateSchemaMap ? [...(own?.keys() ?? [])].map((name) => `${key}.${name}`) : undefined,
      }
    }),
    fields: [...schemas]
      .filter(([path]) => features.some(([key, feature]: any) => {
        const own = feature.generateSchemaMap?.({ config, i18n: {}, props: feature.sanitizedServerFeatureProps, schemaMap: new Map(), schemaPath: '' })
        return [...(own?.keys() ?? [])].some((name) => path === `.lexical_internal_feature.${key}.${name}`)
      }))
      .map(([path, entry]) => [path.replace('.lexical_internal_feature.', ''), ('fields' in entry ? entry.fields : [entry]).map(shape)]),
  }
})
const own = Object.fromEntries(Object.entries(config.i18n.translations as any).map(([name, texts]: any) => [name, texts.lexical]))
await Bun.write('panel.jsonl', [...lines, { translations: own }].map((line) => JSON.stringify(line)).join('\n') + '\n')

const all = await buildConfig({
  secret: 'secret',
  telemetry: false,
  db: { defaultIDType: 'number', init: () => ({}) } as any,
  editor: lexicalEditor(more([BlocksFeature({}), FixedToolbarFeature(), TableFeature(), TextStateFeature()])),
  i18n: { supportedLanguages: translations },
  collections: [],
})
const texts = Object.entries(all.i18n.translations as any).map(([name, texts]: any) => [name, texts.lexical])
await Bun.write('../../src/texts.json', JSON.stringify(Object.fromEntries(texts), null, 2) + '\n')
process.exit()
