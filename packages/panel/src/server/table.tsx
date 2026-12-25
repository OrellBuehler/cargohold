import type { I18nClient } from '@payloadcms/translations'
import type {
  ClientConfig,
  Column,
  ColumnPreference,
  PaginatedDocs,
  SanitizedPermissions,
} from 'payload'
import type { ReactElement, ReactNode } from 'react'

import { useAuth, useConfig, useTranslation } from '@payloadcms/ui'
import { renderTable } from '@payloadcms/ui/utilities/renderTable'
import { cloneElement, useMemo } from 'react'

import { copyFields } from './fields.ts'

export type TableData = {
  collectionSlug: string | string[]
  columns: ColumnPreference[]
  customCells?: Record<string, ReactElement<any> | ReactNode[]>
  customLabels?: Record<string, null | ReactElement<any>>
  data: PaginatedDocs
  documentURLs?: Record<string, null | string>
  enableRowSelections?: boolean
} & Partial<
  Pick<
    Parameters<typeof renderTable>[0],
    | 'customCellProps'
    | 'groupByFieldPath'
    | 'groupByValue'
    | 'heading'
    | 'hierarchyParentFieldName'
    | 'key'
    | 'orderableFieldName'
    | 'query'
    | 'renderRowTypes'
    | 'tableAppearance'
    | 'viewType'
  >
>

export type TableContext = {
  config: ClientConfig
  i18n: I18nClient
  permissions: SanitizedPermissions
}

export const useTableContext = (): TableContext => {
  const { config } = useConfig()
  const { i18n } = useTranslation()
  const { permissions } = useAuth()
  return useMemo(() => ({ config, i18n, permissions: permissions! }), [config, i18n, permissions])
}

export const buildTable = (
  { config, i18n, permissions }: TableContext,
  {
    collectionSlug,
    customCells,
    customLabels,
    documentURLs,
    enableRowSelections = false,
    orderableFieldName,
    ...table
  }: TableData,
): { columnState: Column[]; Table: ReactNode } => {
  const slugs = [collectionSlug].flat()
  const collections = Object.fromEntries(
    config.collections.map((collection) => [
      collection.slug,
      {
        config: {
          ...collection,
          admin: {
            ...collection.admin,
            ...(documentURLs && { formatDocURL: ({ doc }: any) => documentURLs[doc.id] }),
          },
          ...(slugs.includes(collection.slug) && {
            fields: copyFields(collection.fields, ({ admin, name, type }) => ({
              ...(type === 'richText' && { type: 'text' }),
              ...(type === 'group' &&
                customCells?.[name] && { admin: { ...admin, components: { Cell: true } } }),
            })),
          }),
        },
      },
    ]),
  )
  const payload: any = { collections, config: { routes: config.routes }, importMap: {} }
  const single = Array.isArray(collectionSlug) ? undefined : collectionSlug
  const clientCollectionConfig = config.collections.find(({ slug }) => slug === single)

  const { columnState, Table } = renderTable({
    ...table,
    clientCollectionConfig,
    clientConfig: config,
    collectionConfig: single ? (collections[single]!.config as any) : undefined,
    collections: single ? undefined : slugs,
    enableRowSelections,
    fieldPermissions: single ? permissions.collections?.[single]?.fields : (true as any),
    i18n,
    orderableFieldName: orderableFieldName!,
    payload,
    req: { payload } as any,
    useAsTitle: collections[slugs[0]!]?.config.admin.useAsTitle,
  })

  for (const column of columnState as any[]) {
    const label = customLabels?.[column.accessor]
    if (label !== undefined && single) {
      column.CustomLabel = label && cloneElement(label, { field: column.field, ...label.props })
      column.Heading = cloneElement(column.Heading, { Label: column.CustomLabel })
    }
    const cell = customCells?.[column.accessor]
    if (cell) {
      column.renderedCells = column.renderedCells.map((rendered: ReactElement<any>, row: number) =>
        cloneElement(rendered, {
          CustomComponent: Array.isArray(cell)
            ? (cell[row] ?? null)
            : cloneElement(cell, { ...rendered.props.Fallback.props.clientProps, ...cell.props }),
        }),
      )
    }
  }

  return { columnState, Table }
}
