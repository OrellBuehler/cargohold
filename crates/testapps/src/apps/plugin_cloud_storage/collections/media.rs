use cargohold::{Access, AccessArgs, Collection, Error, Result, Upload, text};

pub fn media() -> Collection {
    Collection::new("media")
        .create_access(media_create_access)
        .update_access(media_update_access)
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .focal_point(true)
                .skip_safe_fetch(true),
        )
        .field(text("alt").label("Alt Text"))
        .versions(false)
}

// Not ported yet: plugin-cloud-storage/collections/Media.ts:6
//
// ({ req }) =>
// !req.headers.has('x-disallow-create') &&
// (Boolean(req.user) || req.headers.has('x-public-create'))
fn media_create_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-cloud-storage/collections/Media.ts:6",
    ))
}

// Not ported yet: plugin-cloud-storage/collections/Media.ts:9
//
// ({ req }) => Boolean(req.user) && !req.headers.has('x-disallow-update')
fn media_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-cloud-storage/collections/Media.ts:9",
    ))
}
