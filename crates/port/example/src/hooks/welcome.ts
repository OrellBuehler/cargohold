import type { CollectionAfterChangeHook } from 'payload'

export const welcome: CollectionAfterChangeHook = async ({ doc, operation, req }) => {
  if (operation === 'create') {
    await req.payload.sendEmail({
      html: `<p>Hello ${doc.name}</p>`,
      subject: 'Welcome',
      to: doc.email,
    })
  }
}
