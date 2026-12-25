use cargohold::{
    Access, AccessArgs, Collection, Error, Function, Response, Result, Upload, UploadHandlerArgs,
    text,
};

pub fn dynamic_media() -> Collection {
    Collection::new("dynamic-media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(dynamic_media_read_access)
        .update_access(|_| true)
        .field(text("alt"))
        .upload(
            Upload::new()
                .handlers([Function::<_, Option<Response>>::new(dynamic_media_handlers)])
                .static_dir("dynamic-media"),
        )
}

// Not ported yet: upload-dynamic/collections/DynamicMedia.ts:13
//
// ({ req }) => (req.fileTransform ? Boolean(req.user) : true)
pub fn dynamic_media_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "upload-dynamic/collections/DynamicMedia.ts:13",
    ))
}

// Not ported yet: upload-dynamic/collections/DynamicMedia.ts:19
//
// (_req, { params }) => {
//   sourceReadCalls.push(params.filename)
// }
pub fn dynamic_media_handlers(_: UploadHandlerArgs) -> Result<Option<Response>> {
    Err(Error::not_implemented(
        "upload-dynamic/collections/DynamicMedia.ts:19",
    ))
}
