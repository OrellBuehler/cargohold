import type { CollectionAfterDeleteHook } from 'payload'

export const deleteComments: CollectionAfterDeleteHook = async ({ id, req }) => {
  const answers = await req.payload.find({
    collection: 'posts',
    depth: 0,
    pagination: false,
    req,
    where: { parent: { equals: id } },
  })
  for await (const answer of answers.docs) {
    await req.payload.delete({ id: answer.id, collection: 'posts', req })
  }
}
