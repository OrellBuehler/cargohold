use cargohold::{
    Collection, Upload,
    http::{HeaderMap, HeaderValue},
    text,
};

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

pub fn media_modify_response_headers(mut headers: HeaderMap) -> HeaderMap {
    headers.insert("x-universal-truth", HeaderValue::from_static("Set"));
    headers
}
