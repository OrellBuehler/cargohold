import type { CollectionBeforeChangeHook } from 'payload'

export const logState: CollectionBeforeChangeHook = ({ data, operation, originalDoc }) => {
  if (operation === 'update' && originalDoc.state !== data.state) {
    data.log = [
      ...(originalDoc.log || []),
      { at: new Date().toISOString(), from: originalDoc.state, to: data.state },
    ]
  }
  return data
}
