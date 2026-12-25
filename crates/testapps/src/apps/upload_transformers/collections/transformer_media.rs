use cargohold::{
    Access, AccessArgs, AfterChangeArgs, BeforeChangeArgs, BeforeDeleteArgs, Collection, Document,
    Error, Result, Upload, text,
};

pub fn transformer_media() -> Collection {
    Collection::new("transformer-media")
        .read_access(transformer_media_read_access)
        .field(text("prefix"))
        .after_change(transformer_media_after_change)
        .before_change(transformer_media_before_change)
        .before_delete(transformer_media_before_delete)
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}

// Not ported yet: upload-transformers/collections/TransformerMedia/index.ts:17
//
// ({ req }) => {
//   const accessMode = req.fileTransform ? 'transform' : 'plain'
//
//   fileRequestEvents.push(`access:${accessMode}`)
//
//   if (req.headers.get(`x-deny-${accessMode}-read`)) {
//     return false
//   }
//
//   return req.fileTransform ? Boolean(req.user) : true
// }
fn transformer_media_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "upload-transformers/collections/TransformerMedia/index.ts:17",
    ))
}

// Not ported yet: upload-transformers/collections/TransformerMedia/index.ts:37
//
// () => {
//   transformerMediaHookCallCounts.afterChange += 1
// }
fn transformer_media_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "upload-transformers/collections/TransformerMedia/index.ts:37",
    ))
}

// Not ported yet: upload-transformers/collections/TransformerMedia/index.ts:42
//
// ({ data }) => {
//   transformerMediaHookCallCounts.beforeChange += 1
//   return data
// }
fn transformer_media_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "upload-transformers/collections/TransformerMedia/index.ts:42",
    ))
}

// Not ported yet: upload-transformers/collections/TransformerMedia/index.ts:48
//
// () => {
//   transformerMediaHookCallCounts.beforeDelete += 1
// }
fn transformer_media_before_delete(_: BeforeDeleteArgs) -> Result<()> {
    Err(Error::not_implemented(
        "upload-transformers/collections/TransformerMedia/index.ts:48",
    ))
}
