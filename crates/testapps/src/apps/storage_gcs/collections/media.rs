use cargohold::{Collection, Upload, text};
use http::HeaderMap;

pub fn media() -> Collection {
    Collection::new("media")
        .upload(
            Upload::new()
                .modify_response_headers(media_modify_response_headers)
                .disable_local_storage(true),
        )
        .field(text("alt").label("Alt Text"))
        .versions(false)
}

// Not ported yet: storage-gcs/collections/Media.ts:6
//
// ({ headers }) {
//   headers.set('X-Universal-Truth', 'Set')
// }
fn media_modify_response_headers(args: HeaderMap) -> HeaderMap {
    args
}
