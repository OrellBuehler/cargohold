import { buildConfig } from '../../../../compat/.payload/packages/payload/src/index.ts'
import { validateQueryPaths } from '../../../../compat/.payload/packages/payload/src/database/queryValidation/validateQueryPaths.ts'
import { buildVersionCollectionFields } from '../../../../compat/.payload/packages/payload/src/versions/buildCollectionFields.ts'
import { sanitizeWhereQuery } from '../../../../compat/.payload/packages/payload/src/database/sanitizeWhereQuery.ts'
import { validateSortQuery } from '../../../../compat/.payload/packages/payload/src/database/queryValidation/validateSortQuery.ts'
import { sanitizeSortQuery } from '../../../../compat/.payload/packages/payload/src/collections/operations/utilities/sanitizeSortQuery.ts'
import { sanitizeJoinQuery } from '../../../../compat/.payload/packages/payload/src/database/sanitizeJoinQuery.ts'
const config = await buildConfig({
  secret: 'secret',
  telemetry: false,
  db: { defaultIDType: 'number', init: () => ({}) } as any,
  localization: { locales: ['en', 'de'], defaultLocale: 'en' },
  collections: [
    { slug: 'posts', versions: { drafts: true }, access: { read: () => true }, fields: [
      { name: 'title', type: 'text' },
      { name: 'headline', type: 'text', localized: true },
      { name: 'token', type: 'text', hidden: true },
      { name: 'note', type: 'text', access: { read: () => false } },
      { name: 'meta', type: 'group', fields: [{ name: 'token', type: 'text', hidden: true }, { name: 'who', type: 'relationship', relationTo: 'people' }] },
      { name: 'author', type: 'relationship', relationTo: 'people' },
      { name: 'editors', type: 'relationship', relationTo: 'people', hasMany: true },
      { name: 'reviewer', type: 'relationship', relationTo: 'people', localized: true },
      { name: 'owner', type: 'relationship', relationTo: 'vault' },
      { name: 'source', type: 'relationship', relationTo: ['people', 'vault'] },
      { name: 'data', type: 'json' },
      { name: 'rows', type: 'array', fields: [{ name: 'label', type: 'text' }, { name: 'private', type: 'text', access: { read: () => false } }] },
      { name: 'authorName', type: 'text', virtual: 'author.name' },
      { name: 'computed', type: 'text', virtual: true },
      { name: 'comments', type: 'join', collection: 'comments', on: 'post' },
      { name: 'content', type: 'blocks', blocks: [
        { slug: 'quote', fields: [{ name: 'quote', type: 'text' }, { name: 'internal', type: 'text', hidden: true }, { name: 'reviewed', type: 'text', access: { read: () => false } }] },
        { slug: 'plain', fields: [{ name: 'words', type: 'text' }, { name: 'reviewed', type: 'number' }] },
      ] },
    ] },
    { slug: 'people', access: { read: () => ({ role: { equals: 'public' } }) }, fields: [
      { name: 'name', type: 'text' }, { name: 'role', type: 'text' }, { name: 'secret', type: 'text', hidden: true },
      { name: 'salary', type: 'text', access: { read: () => false } },
      { name: 'friends', type: 'relationship', relationTo: 'people', hasMany: true },
      { name: 'boss', type: 'relationship', relationTo: 'people' },
    ] },
    { slug: 'comments', access: { read: () => ({ visible: { equals: true } }) }, fields: [
      { name: 'body', type: 'text' }, { name: 'visible', type: 'checkbox' }, { name: 'post', type: 'relationship', relationTo: 'posts' },
    ] },
    { slug: 'vault', access: { read: () => false }, fields: [{ name: 'code', type: 'text' }] },
  ],
})
const payload: any = { config, db: { defaultIDType: 'number' }, collections: Object.fromEntries(config.collections.map((c) => [c.slug, { config: c }])), blocks: {} }
const words = ['equals', 'not_equals', 'in', 'exists', 'like', 'contains'] as const
const values = { contains: 'a', equals: 'a', exists: true, in: ['a'], like: 'a', not_equals: 'a' }

const roots = ['title', 'headline', 'headline.en', 'headline.de', 'headline.fr', 'token', 'note', 'id', '_id', 'createdAt', 'missing', 'title.more', 'relationTo', 'globalType', 'computed', 'authorName', 'data', 'data.some.key', "data.some.ke'y", 'data.a-b', 'rows', 'rows.label', 'rows.id', 'rows.private', 'rows.missing', 'meta', 'meta.token', 'meta__token', 'content', 'content.quote', 'content.internal', 'content.reviewed', 'content.words', 'content.id', 'content.blockType', 'content.blockType.more', 'content.missing', 'source', 'source.value', 'source.relationTo', 'source.name', 'hash', 'salt', '_status', '_status.en', 'deletedAt', 'createdBy', 'createdBy.value', 'createdBy.relationTo', 'createdBy.email', 'createdBy.hash', 'createdBy.missing', '', '.', 'title.', '.title']
const relations = ['author', 'editors', 'reviewer', 'reviewer.de', 'owner', 'meta.who', 'comments']
const targets = ['', '.id', '.name', '.role', '.secret', '.salary', '.missing', '.code', '.body', '.visible', '.createdAt', '.friends', '.friends.name', '.friends.salary', '.boss.name', '.boss.id', '.boss.boss.role', '.boss.missing', '.boss.boss.missing', '.boss.name.more', '.post.title', '.post.note', '.post.token']
const paths = [...roots, ...relations.flatMap((relation) => targets.map((target) => relation + target))]

const cases: any[] = paths.flatMap((path) => [
  ...words
    .filter((word) => roots.includes(path) || ['contains', 'equals'].includes(word))
    .map((word) => ({ where: { [path]: { [word]: values[word] } } })),
  { sort: ['title', `-${path}`] },
])
for (const path of ['parent', 'latest', 'autosave', 'publishedLocale', 'createdAt', 'updatedAt', 'title', 'version', 'version._status', 'version.createdBy.email', 'version.title', 'version.headline', 'version.headline.de', 'version.token', 'version.note', 'version.meta.token', 'version.missing', 'version.author.name', 'version.author.salary', 'version.editors.name', 'version.owner.code', 'version.rows.private', 'version.content.internal', 'version.content.words', 'parent.title', 'parent.note']) {
  cases.push({ versions: { [path]: { equals: 'a' } } })
}
const nested = [{ name: { equals: 'a' } }, { salary: { equals: 'a' } }, { secret: { equals: 'a' } }, { missing: { equals: 'a' } }, { 'boss.name': { equals: 'a' } }, { or: [{ name: { equals: 'a' } }, { friends: { contains: { name: { equals: 'b' } } } }] }, { friends: { equals: { salary: { equals: 'a' } } } }]
for (const path of ['editors', 'author', 'title', 'source', 'comments', 'author.friends', 'data']) {
  for (const word of ['contains', 'equals', 'not_equals', 'like', 'in'] as const) {
    for (const value of nested) {
      cases.push({ where: { [path]: { [word]: value } } })
    }
    cases.push({ where: { [path]: { [word]: [{ name: { equals: 'a' } }] } } })
  }
}
cases.push(
  { where: { or: [{ 'author.name': { equals: 'a' } }, { title: { equals: 'b' }, 'comments.body': { equals: 'c' } }] } },
  { where: { 'author.name': { equals: 'a', not_equals: 'b' } } },
  { where: { authorName: { equals: 'a' }, title: { equals: 'b' } } },
  { where: { authorName: { equals: 'a' }, and: [{ authorName: { equals: 'b' } }] } },
  { joins: undefined },
  { joins: false },
  { joins: { comments: false } },
  { joins: { comments: { limit: 1, sort: '-body' } } },
  { joins: { comments: { where: { body: { equals: 'a' } } } } },
  { joins: { comments: { where: { missing: { equals: 'a' } } } } },
  { joins: { comments: { where: { 'post.title': { equals: 'a' } } } } },
  { joins: { comments: { where: { 'post.note': { equals: 'a' } } } } },
  { joins: { comments: { sort: 'post.note' } } },
)

const { slug } = config.collections[0]!
const collectionConfig = payload.collections[slug].config

const answer = async (given: any, locale: string, overrideAccess: boolean) => {
  const req: any = { context: {}, locale, payload, t: (key: string) => key, user: null }
  const where = structuredClone(given.where ?? given.versions)
  try {
    if (where) {
      sanitizeWhereQuery({ fields: collectionConfig.flattenedFields, payload, where })
      const versionFields = given.versions && buildVersionCollectionFields(config, collectionConfig, true)
      await validateQueryPaths({ collectionConfig, overrideAccess, req, versionFields, where })
      return where
    }
    if (given.sort) {
      const sort = sanitizeSortQuery({ fields: collectionConfig.flattenedFields, sort: given.sort })
      await validateSortQuery({ collectionConfig, overrideAccess, req, sort })
      return [sort].flat()
    }
    return await sanitizeJoinQuery({ collectionConfig, joins: structuredClone(given.joins), overrideAccess, req })
  } catch (error: any) {
    return error.message
  }
}

const lines = []
for (const given of cases) {
  const isLocalized = /headline|reviewer/.test(JSON.stringify(given))
  for (const locale of isLocalized ? ['en', 'all'] : ['en']) {
    lines.push(JSON.stringify({ ...given, answer: await answer(given, locale, false), locale, overridden: await answer(given, locale, true) }))
  }
}
console.log(lines.join('\n'))
