import type { CollectionAfterChangeHook } from 'payload'

export const tellWebsite: CollectionAfterChangeHook = async ({ doc, previousDoc, req }) => {
  const paths = [doc.slug, previousDoc?.slug].filter(Boolean)
  try {
    const answer = await fetch(`${process.env.WEBSITE_URL}/api/revalidate`, {
      body: JSON.stringify({ paths }),
      headers: {
        'Content-Type': 'application/json',
        'x-secret': process.env.WEBSITE_SECRET || '',
      },
      method: 'POST',
    })
    if (!answer.ok) {
      req.payload.logger.warn(`The website answered with ${answer.status}`)
    }
  } catch (error) {
    req.payload.logger.error({ err: error, msg: 'The website did not answer' })
  }
  return doc
}
