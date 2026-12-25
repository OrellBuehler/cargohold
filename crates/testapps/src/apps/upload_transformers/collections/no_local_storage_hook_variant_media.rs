use cargohold::{AfterChangeArgs, Collection, Document, Error, Result, Upload};

// Not ported yet: upload-transformers/collections/NoLocalStorageHookVariantMedia/index.ts:9
//
// ({
//   doc,
//   req,
// }) => {
//   for (const [variantName, variant] of Object.entries(doc.variants ?? {})) {
//     const buffer = req.payloadUploadSizes?.[variantName]
//
//     if (buffer && variant?.filename) {
//       noLocalStorageStoredFiles.set(variant.filename, buffer)
//     }
//   }
// }
fn store_variant_files(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "upload-transformers/collections/NoLocalStorageHookVariantMedia/index.ts:9",
    ))
}

pub fn no_local_storage_hook_variant_media() -> Collection {
    Collection::new("no-local-storage-hook-variant-media")
        .after_change(store_variant_files)
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .mime_types(["video/*"]),
        )
        .versions(false)
}
