import type { ClientField } from 'payload'

export const copyFields = (fields: ClientField[], change: (field: any) => object): any[] =>
  fields.map((field: any) => ({
    ...field,
    ...change(field),
    ...(field.fields && { fields: copyFields(field.fields, change) }),
    ...(field.tabs && {
      tabs: field.tabs.map((tab: any) => ({ ...tab, fields: copyFields(tab.fields, change) })),
    }),
    ...(field.blocks && { blocks: field.blocks.map((block: any) => copyBlock(block, change)) }),
  }))

export const copyBlock = (block: any, change: (field: any) => object) =>
  typeof block === 'string' ? block : { ...block, fields: copyFields(block.fields, change) }
