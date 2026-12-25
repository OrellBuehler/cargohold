import type { CollectionAfterChangeHook } from 'payload'

export const announceOrder: CollectionAfterChangeHook = async ({ doc, operation, req }) => {
  const settings = await req.payload.findGlobal({ slug: 'settings', depth: 0, req })
  if (operation !== 'create' || !settings.sendsEmails) {
    return doc
  }
  const { docs } = await req.payload.find({
    collection: 'users',
    limit: 0,
    req,
    where: { roles: { contains: 'admin' } },
  })
  const emails = docs.map((user) => user.email).filter(Boolean)
  try {
    await Promise.all(
      emails.map((to) =>
        req.payload.sendEmail({ subject: `Order ${doc.number}`, text: String(doc.total), to }),
      ),
    )
  } catch (err) {
    req.payload.logger.error({ err, msg: 'The order was not announced' })
  }
  return doc
}
