import type { CollectionAfterChangeHook } from 'payload'

export const queueSync: CollectionAfterChangeHook = async ({ context, doc, previousDoc, req }) => {
  if (context.skipsSync || previousDoc?.state === doc.state) {
    return doc
  }
  await req.payload.jobs.queue({ input: { order: doc.id }, req, task: 'sync' })
  return doc
}
