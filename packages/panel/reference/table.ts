import { DefaultCell } from '@payloadcms/ui'
import { RscEntryLexicalCell } from '@payloadcms/richtext-lexical/rsc'
import { createElement, isValidElement } from 'react'

import { renderTable as render } from '../../packages/ui/src/utilities/renderTable.tsx'

export { renderFilters } from '../../packages/ui/src/utilities/renderTable.tsx'

const clientReference = Symbol.for('react.client.reference')

export const tables = new WeakMap<object, any>()

const describeCells = ({ field: { type }, renderedCells }: any) => {
  if (type === 'group' && !renderedCells.length) {
    return []
  }
  const custom = renderedCells.map(({ props }: any) => props.CustomComponent)
  const first = custom.find((cell: any) => isValidElement(cell)) as any
  if (custom.every((cell: any) => cell === undefined) || first?.type === DefaultCell) {
    return undefined
  }
  if (first?.type.$$typeof !== clientReference && first?.type !== RscEntryLexicalCell) {
    return custom
  }
  const {
    cellData,
    collectionSlug,
    customCellProps,
    field,
    link,
    linkURL,
    rowData,
    viewType,
    ...props
  } = first.props
  return createElement(first.type, first.type === RscEntryLexicalCell ? {} : props)
}

const describeLabel = (label: any) => {
  const { field, ...props } = label?.props ?? {}
  return label && createElement(label.type, label.type.$$typeof === clientReference ? props : label.props)
}

const entries = (columns: any[], value: (column: any) => unknown) => {
  const found = columns.map((column) => [column.accessor, value(column)]).filter(([, item]) => item !== undefined)
  return found.length ? Object.fromEntries(found) : undefined
}

const describeTable = (args: any, columnState: any[]) => {
  const linked = columnState.find(({ active, isLinkedColumn }) => active && isLinkedColumn)
  const field = args.clientCollectionConfig?.fields.find(({ name }: any) => name === args.groupByFieldPath)
  return {
    columns: args.columns,
    customCellProps: args.customCellProps,
    customCells: entries(columnState, describeCells),
    customLabels: entries(columnState, ({ CustomLabel }) => describeLabel(CustomLabel)),
    documentURLs: args.collectionConfig?.admin.formatDocURL
      ? Object.fromEntries(
          (linked?.renderedCells ?? [])
            .map(({ props }: any) => props.Fallback.props.clientProps)
            .map(({ link, linkURL, rowData }: any) => [rowData.id, link ? linkURL : null]),
        )
      : undefined,
    heading: field?.type === 'relationship' ? args.heading : undefined,
    hierarchyParentFieldName: args.hierarchyParentFieldName,
  }
}

export const renderTable: typeof render = (args) => {
  const { columnState, Table } = render(args)
  const table = describeTable(args, columnState)
  tables.set(columnState, table)
  tables.set(Table as object, table)
  return { columnState, Table }
}
