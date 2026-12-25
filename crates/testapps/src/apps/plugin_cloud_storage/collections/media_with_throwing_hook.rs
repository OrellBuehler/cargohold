use cargohold::{
    AfterChangeArgs, Collection, Document, Error, FieldAdmin, Result, Upload, checkbox, text,
};

pub fn media_with_throwing_hook() -> Collection {
    Collection::new("media-with-throwing-hook")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("alt"))
        .field(
            checkbox("shouldThrow")
                .admin(FieldAdmin::new().description(
                    "When enabled, the afterChange hook throws during updates. Used \
        to test upload cleanup after a hook failure.",
                ))
                .default_value(false),
        )
        .after_change(media_with_throwing_hook_after_change)
        .upload(Upload::new().disable_local_storage(true))
        .versions(false)
}

// Not ported yet: plugin-cloud-storage/collections/MediaWithThrowingHook.ts:32
//
// ({ doc, operation }) => {
//   if (operation === 'update' && doc.shouldThrow) {
//     throw new APIError(throwingHookError, 500, null, true)
//   }
//
//   return doc
// }
fn media_with_throwing_hook_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "plugin-cloud-storage/collections/MediaWithThrowingHook.ts:32",
    ))
}
