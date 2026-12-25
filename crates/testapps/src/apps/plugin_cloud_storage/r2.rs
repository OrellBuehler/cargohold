use cargohold::{Error, Req, Response, Result};

// Not ported yet: plugin-cloud-storage/r2.ts:11
//
// (req) => {
//   if (!r2TestStorage.bucket) {
//     throw new Error('R2 test bucket has not been initialized')
//   }
//
//   return getHandleMultiPartUpload({
//     access: hasCustomAccess ? ({ req }) => !req.headers.has('x-disallow-access') : undefined,
//     bucket: r2TestStorage.bucket,
//     collections: { [mediaSlug]: true },
//   })(req)
// }
pub fn post_storage_r2_multi_part_upload_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("plugin-cloud-storage/r2.ts:11"))
}
