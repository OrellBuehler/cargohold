import type { CollectionAfterChangeHook, Payload } from 'payload'

const welcome = async (payload: Payload, project) => {
  const { docs } = await payload.find({
    collection: 'users',
    limit: project.members.length,
    where: { id: { in: project.members } },
  })
  for (const user of docs) {
    await payload.sendEmail({ subject: `Welcome to ${project.title}`, to: user.email })
  }
}

export const welcomeMembers: CollectionAfterChangeHook = ({ doc, operation, req }) => {
  const { payload } = req
  if (operation === 'create' && doc.members) {
    welcome(payload, doc).catch((err) => payload.logger.error({ err, msg: 'No mail was sent' }))
  }
  setTimeout(() => {
    payload.logger.info(`Project ${doc.id} was saved`)
  }, 0)
  void payload.update({
    collection: 'projects',
    data: { hasChild: true },
    where: { id: { equals: doc.parent } },
  })
  return doc
}
