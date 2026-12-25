use cargohold::{Document, Error, ReadHookArgs, Result};

// Not ported yet: src/collections/Posts/hooks/populateAuthors.ts:8
//
// async ({ doc, req, req: { payload } }) => {
//   if (doc?.authors && doc?.authors?.length > 0) {
//     const authorDocs: User[] = []
//
//     for (const author of doc.authors) {
//       try {
//         const authorDoc = await payload.findByID({
//           id: typeof author === 'object' ? author?.id : author,
//           collection: 'users',
//           depth: 0,
//           overrideAccess: true,
//         })
//
//         if (authorDoc) {
//           authorDocs.push(authorDoc)
//         }
//
//         if (authorDocs.length > 0) {
//           doc.populatedAuthors = authorDocs.map((authorDoc) => ({
//             id: authorDoc.id,
//             name: authorDoc.name,
//           }))
//         }
//       } catch {
//         // swallow error
//       }
//     }
//   }
//
//   return doc
// }
pub fn populate_authors(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "src/collections/Posts/hooks/populateAuthors.ts:8",
    ))
}
