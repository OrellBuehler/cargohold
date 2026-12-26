import type { CollectionAfterChangeHook } from 'payload'

export const syncMembers: CollectionAfterChangeHook = async ({ doc, previousDoc, req }) => {
  const removed = (previousDoc?.members || []).filter((id) => !(doc.members || []).includes(id))
  const added = (doc.members || []).filter((id) => !(previousDoc?.members || []).includes(id))
  for (const id of [...removed, ...added]) {
    const user = await req.payload.findByID({ id, collection: 'users', depth: 0, req })
    const projects = new Set(user.projects || [])
    if (added.includes(id)) {
      projects.add(doc.id)
    } else {
      projects.delete(doc.id)
    }
    await req.payload.update({
      id,
      collection: 'users',
      data: { projects: Array.from(projects) },
      req,
    })
  }
  return doc
}
