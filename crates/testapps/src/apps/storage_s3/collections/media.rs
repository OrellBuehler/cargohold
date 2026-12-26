use cargohold::{
    AccessArgs, Collection, Upload,
    http::{HeaderMap, HeaderValue},
    js::{Header, Js},
    text,
};

pub fn media() -> Collection {
    Collection::new("media")
        .create_access(|args: AccessArgs| {
            args.req.user.is_some() && !args.req.headers.header("x-disallow-create").is("true")
        })
        .update_access(|args: AccessArgs| {
            args.req.user.is_some() && !args.req.headers.header("x-disallow-update").is("true")
        })
        .upload(
            Upload::new()
                .modify_response_headers(media_modify_response_headers)
                .disable_local_storage(true),
        )
        .field(text("alt").label("Alt Text"))
        .versions(false)
}

fn media_modify_response_headers(mut headers: HeaderMap) -> HeaderMap {
    headers.insert("x-universal-truth", HeaderValue::from_static("Set"));
    headers
}
