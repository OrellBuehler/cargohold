use cargohold::{AfterChangeArgs, AfterDeleteArgs, Document, Error, Result};

// Not ported yet: src/collections/Posts/hooks/revalidatePost.ts:7
//
// ({
//   doc,
//   previousDoc,
//   req: { payload, context },
// }) => {
//   if (!context.disableRevalidate) {
//     if (doc._status === 'published') {
//       const path = `/posts/${doc.slug}`
//
//       payload.logger.info(`Revalidating post at path: ${path}`)
//
//       revalidatePath(path)
//       revalidateTag('posts-sitemap', 'max')
//     }
//
//     // If the post was previously published, we need to revalidate the old path
//     if (previousDoc._status === 'published' && doc._status !== 'published') {
//       const oldPath = `/posts/${previousDoc.slug}`
//
//       payload.logger.info(`Revalidating old post at path: ${oldPath}`)
//
//       revalidatePath(oldPath)
//       revalidateTag('posts-sitemap', 'max')
//     }
//   }
//   return doc
// }
pub fn revalidate_post(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "src/collections/Posts/hooks/revalidatePost.ts:7",
    ))
}

// Not ported yet: src/collections/Posts/hooks/revalidatePost.ts:35
//
// ({ doc, req: { context } }) => {
//   if (!context.disableRevalidate) {
//     const path = `/posts/${doc?.slug}`
//
//     revalidatePath(path)
//     revalidateTag('posts-sitemap', 'max')
//   }
//
//   return doc
// }
pub fn revalidate_delete(_: AfterDeleteArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "src/collections/Posts/hooks/revalidatePost.ts:35",
    ))
}
