import { buildConfig, configToJSONSchema } from '../../../../compat/.payload/packages/payload/src/index.ts'
import {
  BlocksFeature,
  BoldFeature,
  HeadingFeature,
  lexicalEditor,
  LinkFeature,
  RelationshipFeature,
  TableFeature,
  UploadFeature,
} from '../../../../compat/.payload/packages/richtext-lexical/src/index.ts'

const text = (name: string, more = {}) => ({ name, type: 'text', ...more }) as any
const rich = (name: string, features?: any, more = {}) =>
  ({
    name,
    type: 'richText',
    editor: features
      ? lexicalEditor({ features: Array.isArray(features) ? features : ({ defaultFeatures }: any) => [...defaultFeatures, ...features()] })
      : undefined,
    ...more,
  }) as any
const named = (name: string, interfaceName: string, features: any[]) =>
  ({ name, type: 'richText', editor: lexicalEditor({ features, interfaceName }) }) as any
const banner = { slug: 'banner', fields: [text('title', { required: true }), rich('inside', [BoldFeature()])] }
const sized = () => HeadingFeature({ enabledHeadingSizes: ['h2', 'h1'] })

const config = await buildConfig({
  secret: 'secret',
  telemetry: false,
  db: { defaultIDType: 'number', init: () => ({}) } as any,
  editor: lexicalEditor(),
  typescript: { generateInputTypes: true },
  blocks: [{ slug: 'shared', interfaceName: 'SharedBlock', fields: [text('name')] }],
  collections: [
    { slug: 'media', upload: true, fields: [text('alt')] },
    { slug: 'files', upload: true, fields: [{ name: 'id', type: 'text' }] },
    { slug: 'hidden', admin: { enableRichTextRelationship: false }, fields: [text('name')] },
    {
      slug: 'posts',
      fields: [
        rich('plain'),
        rich('needed', undefined, { required: true }),
        rich('same', () => []),
        rich('small', [BoldFeature()]),
        rich('sizes', [sized()]),
        rich('noSizes', [HeadingFeature({ enabledHeadingSizes: [] })]),
        rich('table', [TableFeature()]),
        rich('link', [LinkFeature({ fields: ({ defaultFields }) => [...defaultFields, text('rel', { required: true }), { type: 'row', fields: [text('inRow')] }] })]),
        rich('noAuto', [LinkFeature({ disableAutoLinks: true })]),
        rich('relation', [RelationshipFeature({ enabledCollections: ['posts'] })]),
        rich('without', [RelationshipFeature({ disabledCollections: ['pages', 'posts'] })]),
        rich('upload', [UploadFeature({ collections: { media: { fields: [text('caption', { required: true })] } } })]),
        rich('oneUpload', [UploadFeature({ enabledCollections: ['files'] })]),
        rich('blocks', () => [BlocksFeature({ blocks: [banner, 'shared' as any], inlineBlocks: [{ slug: 'mention', fields: [text('name')] }] })]),
        rich('oneBlock', [BlocksFeature({ blocks: [banner] })]),
        named('first', 'FirstNodes', [sized()]),
        named('second', 'SecondNodes', [sized()]),
        named('third', 'ThirdNodes', [RelationshipFeature()]),
        named('fourth', 'FourthNodes', [RelationshipFeature()]),
      ],
    },
    { slug: 'pages', fields: [rich('plain'), named('first', 'FirstNodes', [sized()]), rich('upload', [UploadFeature()])] },
  ],
})
const { jsonSchema, typeStringDefinitions } = configToJSONSchema(config, 'number')
const defs = Object.entries(jsonSchema.$defs as any).filter(([name]) => /^(Lexical|pages|posts|[A-Z].*Nodes|Banner|Mention|SharedBlock)/.test(name))
const lines = [...defs, ['types', [...typeStringDefinitions]]].map((line) => JSON.stringify(line))
await Bun.write('schema.jsonl', lines.join('\n') + '\n')
process.exit()
