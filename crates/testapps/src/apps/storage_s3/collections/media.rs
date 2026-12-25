use cargohold::{Access, AccessArgs, Collection, Error, Result, Upload, text};
use http::HeaderMap;

pub fn media() -> Collection {
    Collection::new("media")
        .create_access(media_create_access)
        .update_access(media_update_access)
        .upload(
            Upload::new()
                .modify_response_headers(media_modify_response_headers)
                .disable_local_storage(true),
        )
        .field(text("alt").label("Alt Text"))
        .versions(false)
}

// Not ported yet: storage-s3/collections/Media.ts:6
//
// ({ req }) => Boolean(req.user) && req.headers.get('x-disallow-create') !== 'true'
fn media_create_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("storage-s3/collections/Media.ts:6"))
}

// Not ported yet: storage-s3/collections/Media.ts:7
//
// ({ req }) => Boolean(req.user) && req.headers.get('x-disallow-update') !== 'true'
fn media_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("storage-s3/collections/Media.ts:7"))
}

// Not ported yet: storage-s3/collections/Media.ts:10
//
// ({ headers }) {
//   headers.set('X-Universal-Truth', 'Set')
// }
fn media_modify_response_headers(args: HeaderMap) -> HeaderMap {
    args
}
