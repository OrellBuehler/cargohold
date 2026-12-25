use cargohold::{Document, Error, GlobalAfterChangeArgs, Result};

// Not ported yet: src/Header/hooks/revalidateHeader.ts:5
//
// ({ doc, req: { payload, context } }) => {
//   if (!context.disableRevalidate) {
//     payload.logger.info(`Revalidating header`)
//
//     revalidateTag('global_header', 'max')
//   }
//
//   return doc
// }
pub fn revalidate_header(_: GlobalAfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "src/Header/hooks/revalidateHeader.ts:5",
    ))
}
