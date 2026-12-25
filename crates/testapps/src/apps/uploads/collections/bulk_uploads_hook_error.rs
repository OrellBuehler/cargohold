use cargohold::{
    BeforeChangeArgs, Collection, CollectionAdmin, Document, Error, Result, Upload, checkbox, text,
};

pub fn bulk_uploads_hook_error_collection() -> Collection {
    Collection::new("bulk-uploads-hook-error")
        .upload(Upload::new().static_dir("media"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(checkbox("shouldFail"))
        .before_change(bulk_uploads_hook_error_before_change)
        .versions(false)
}

// Not ported yet: uploads/collections/BulkUploadsHookError/index.ts:32
//
// ({ data }) => {
//   if (data?.shouldFail) {
//     throw new APIError('Simulated hook error in beforeChange', 422, undefined, true)
//   }
//   return data
// }
fn bulk_uploads_hook_error_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "uploads/collections/BulkUploadsHookError/index.ts:32",
    ))
}
