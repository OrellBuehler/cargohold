import type { ClientField, PaginatedDocs } from 'payload'
import type { ComponentType, ReactNode } from 'react'

import {
  DefaultListView,
  HierarchyListView,
  HydrateHierarchyProvider,
  HydratePreferences,
  ListQueryProvider,
} from '@payloadcms/ui'
import { formatDate } from '@payloadcms/ui/shared'
import { getTranslation } from '@payloadcms/translations'
import { flattenAllFields, formatAdminURL } from 'payload/shared'
import { useMemo } from 'react'

import { buildTable, type TableContext, type TableData, useTableContext } from './table.tsx'

type Group = {
  customCells?: TableData['customCells']
  data: PaginatedDocs
  heading?: string
  value: string
}

const headingOf = (
  { heading, value }: Group,
  field: ClientField | undefined,
  { config, i18n }: TableContext,
) => {
  if (value === 'null') {
    return i18n.t('general:noValue')
  }
  switch (field?.type) {
    case 'checkbox':
      return i18n.t(value === 'true' ? 'general:true' : 'general:false')
    case 'date':
      return formatDate({ date: value, i18n, pattern: config.admin.dateFormat })
    case 'radio':
    case 'select': {
      const option = field.options.find(
        (option) => (typeof option === 'string' ? option : option.value) === value,
      )
      const label = option && typeof option !== 'string' && getTranslation(option.label, i18n)
      return typeof label === 'string' ? label : value
    }
    default:
      return heading || value || i18n.t('general:noValue')
  }
}

type ListViewProps = {
  baseFilter?: any
  Component?: ComponentType<any>
  groups?: Group[]
  hierarchy?: any
  isInDrawer?: boolean
  preferences?: any
} & Record<string, any> &
  { collectionSlug: string } &
  Omit<TableData, 'columns'> & { columns?: TableData['columns'] }

const Content = ({
  baseFilter,
  collectionSlug,
  columns,
  Component,
  context,
  customCellProps,
  customCells,
  customLabels,
  data,
  groups,
  hierarchy,
  hierarchyParentFieldName,
  isInDrawer,
  preferences,
  query,
  ...props
}: ListViewProps & { context: TableContext }) => {
  const { config, permissions } = context
  const { documentURLs, enableRowSelections, viewType } = props
  const { orderable } = config.collections.find(({ slug }) => slug === collectionSlug)!
  const orderableFieldName = orderable === true ? '_order' : undefined
  const groupBy = query?.groupBy?.replace(/^-/, '')

  const groupedData = useMemo(() => {
    if (!groups) {
      return undefined
    }
    const { fields } = context.config.collections.find(({ slug }) => slug === collectionSlug)!
    const field = flattenAllFields({ fields: fields as any }).find(({ name }) => name === groupBy)
    return groups.map((group) => ({ ...group, heading: headingOf(group, field as any, context) }))
  }, [collectionSlug, context, groupBy, groups])

  const { columnState, Table } = useMemo(() => {
    if (!columns) {
      return { columnState: [], Table: null }
    }
    const table = {
      collectionSlug,
      columns,
      customCellProps,
      customCells,
      customLabels,
      data: data!,
      documentURLs,
      enableRowSelections,
      hierarchyParentFieldName,
      orderableFieldName,
      query,
      viewType,
    }
    if (!groupedData) {
      return buildTable(context, table)
    }
    const tables = groupedData.map(({ customCells, data, heading, value }) =>
      buildTable(context, {
        ...table,
        customCells,
        data,
        groupByFieldPath: groupBy,
        groupByValue: value,
        heading,
        key: `table-${value}`,
      }),
    )
    return {
      columnState: tables[0]?.columnState,
      Table: tables.length ? tables.map(({ Table }) => Table) : null,
    }
  }, [
    collectionSlug,
    columns,
    context,
    customCellProps,
    customCells,
    customLabels,
    data,
    documentURLs,
    enableRowSelections,
    groupBy,
    groupedData,
    hierarchyParentFieldName,
    orderableFieldName,
    query,
    viewType,
  ])

  const View: ComponentType<any> =
    Component ?? (viewType === 'hierarchy' ? HierarchyListView : DefaultListView)
  const view: ReactNode = (
    <View
      {...props}
      baseFilter={baseFilter}
      collectionSlug={collectionSlug}
      columnState={columnState}
      groupedData={groupedData}
      hasCreatePermission={permissions.collections?.[collectionSlug]?.create}
      listPreferences={preferences}
      newDocumentURL={formatAdminURL({
        adminRoute: config.routes.admin,
        path: `/collections/${collectionSlug}/create`,
      })}
      Table={Table}
    />
  )

  return (
    <>
      <HydratePreferences collectionSlug={collectionSlug} preferences={preferences} />
      {hierarchy ? (
        <>
          <HydrateHierarchyProvider
            {...hierarchy}
            baseFilter={baseFilter}
            collectionSlug={collectionSlug}
            tableData={data}
          />
          {view}
        </>
      ) : (
        <ListQueryProvider
          baseFilter={baseFilter}
          collectionSlug={collectionSlug}
          data={data}
          modifySearchParams={!isInDrawer}
          orderableFieldName={orderableFieldName}
          query={query}
        >
          {view}
        </ListQueryProvider>
      )}
    </>
  )
}

export const ListView = (props: ListViewProps) => {
  const context = useTableContext()
  return useMemo(() => <Content {...props} context={context} />, [context, props])
}
