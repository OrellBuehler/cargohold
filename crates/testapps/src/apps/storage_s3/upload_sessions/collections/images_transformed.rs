use cargohold::{Access, AccessArgs, Collection, Error, Result, Upload, document, text};

pub fn images_transformed() -> Collection {
    Collection::new("images-transformed")
        .create_access(images_transformed_create_access)
        .field(text("title"))
        .field(text("caption").localized())
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .mime_types(["image/*"])
                .transfer(
                    document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
                ),
        )
        .versions(false)
}

// Not ported yet: storage-s3/upload-sessions/collections/ImagesTransformed.ts:10
//
// ({ req }) => {
//   const requiredLocale = req.headers.get('x-required-locale')
//
//   return Boolean(req.user) && (!requiredLocale || req.locale === requiredLocale)
// }
fn images_transformed_create_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "storage-s3/upload-sessions/collections/ImagesTransformed.ts:10",
    ))
}
