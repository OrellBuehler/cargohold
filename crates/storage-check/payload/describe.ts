const tableName = '\u0000'

const dbName = (name: any) =>
  typeof name === 'function' ? { template: name({ tableName }) } : name

const defaultValue = (value: any) =>
  typeof value === 'function'
    ? { isFunction: true }
    : value === undefined
      ? undefined
      : { value: value instanceof Date ? value.toISOString() : value }

const describeField = (field: any): any => ({
  name: field.name,
  type: field.type,
  blocks: field.type === 'blocks' ? field.blocks.map(describeBlock) : undefined,
  collection: field.type === 'join' ? field.collection : undefined,
  custom: field.custom && {
    useCaseInsensitiveComparison: field.custom.useCaseInsensitiveComparison?.(),
  },
  dbName: dbName(field.dbName),
  defaultLimit: field.defaultLimit,
  defaultSort: field.defaultSort,
  defaultValue: defaultValue(field.defaultValue),
  enumName: dbName(field.enumName),
  fields: field.fields?.map(describeField),
  hasCondition: Boolean(field.admin?.condition),
  hasMany: field.hasMany,
  index: field.index,
  localized: field.localized,
  on: field.on,
  options: field.options?.map((option: any) => (typeof option === 'string' ? option : option.value)),
  relationTo: field.relationTo,
  required: field.required,
  tabs: field.tabs?.map((tab: any) => describeField({ ...tab, type: 'tab' })),
  unique: field.unique,
  virtual: field.virtual,
  ...(field.type === 'date' && {
    pickerAppearance: field.admin?.date?.pickerAppearance,
    timezone: field.timezone,
  }),
})

const describeBlock = (block: any): any =>
  typeof block === 'string'
    ? block
    : { slug: block.slug, dbName: dbName(block.dbName), fields: block.fields.map(describeField) }

const describeVersions = (versions: any) =>
  versions && { autosave: Boolean(versions.drafts?.autosave), drafts: Boolean(versions.drafts) }

export const describeConfig = (config: any) => ({
  timezones: config.admin?.timezones,
  indexSortableFields: config.indexSortableFields,
  blocks: (config.blocks ?? []).map(describeBlock),
  collections: config.collections.map((collection: any) => ({
    slug: collection.slug,
    dbName: dbName(collection.dbName),
    defaultSort: collection.defaultSort,
    fields: collection.fields.map(describeField),
    filenameCompoundIndex: collection.upload?.filenameCompoundIndex,
    indexes: collection.sanitizedIndexes.map((index: any) => ({
      fields: index.fields.map(({ localizedPath, path, pathHasLocalized }: any) => ({
        localizedPath,
        path,
        pathHasLocalized,
      })),
      requireExists: index.requireExists,
      unique: index.unique,
    })),
    joins: [...Object.values(collection.joins ?? {}).flat(), ...(collection.polymorphicJoins ?? [])].map(
      ({ field, joinPath }: any) => ({ field: describeField(field), joinPath }),
    ),
    timestamps: collection.timestamps,
    versions: describeVersions(collection.versions),
  })),
  globals: config.globals.map((global: any) => ({
    slug: global.slug,
    dbName: dbName(global.dbName),
    fields: global.fields.map(describeField),
    versions: describeVersions(global.versions),
  })),
  localization: config.localization && {
    defaultLocale: config.localization.defaultLocale,
    locales: config.localization.localeCodes,
  },
})

export const describeAdapter = (adapter: any) => ({
  name: adapter.name,
  allowAdditionalKeys: adapter.allowAdditionalKeys,
  allowIDOnCreate: adapter.allowIDOnCreate,
  autoIncrement: adapter.autoIncrement,
  autoPluralization: adapter.autoPluralization,
  blocksAsJSON: adapter.blocksAsJSON,
  collation: adapter.collation,
  disableFallbackSort: adapter.disableFallbackSort,
  disableIndexHints: adapter.disableIndexHints,
  extensions: Object.keys(adapter.extensions ?? {}),
  hasTransactions: Boolean(adapter.transactionOptions),
  idType: adapter.idType,
  localesSuffix: adapter.localesSuffix,
  operatorHandlers: (adapter.operatorHandlers ?? []).map(({ name }: any) => name),
  relationshipsSuffix: adapter.relationshipsSuffix,
  schemaName: adapter.schemaName,
  useAlternativeDropDatabase: adapter.useAlternativeDropDatabase,
  useBigIntForNumberIDs: adapter.useBigIntForNumberIDs,
  useJoinAggregations: adapter.useJoinAggregations,
  versionsSuffix: adapter.versionsSuffix,
})
