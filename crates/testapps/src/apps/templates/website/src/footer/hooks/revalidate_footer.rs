use cargohold::{Document, Error, GlobalAfterChangeArgs, Result};

// Not ported yet: src/Footer/hooks/revalidateFooter.ts:5
//
// ({ doc, req: { payload, context } }) => {
//   if (!context.disableRevalidate) {
//     payload.logger.info(`Revalidating footer`)
//
//     revalidateTag('global_footer', 'max')
//   }
//
//   return doc
// }
pub fn revalidate_footer(_: GlobalAfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "src/Footer/hooks/revalidateFooter.ts:5",
    ))
}
