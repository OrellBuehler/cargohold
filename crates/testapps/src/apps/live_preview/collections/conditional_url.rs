use cargohold::{
    Collection, CollectionAdmin, Error, Function, LivePreview, PreviewUrl, Result, UrlArgs,
    checkbox, text,
};

pub fn conditional_url() -> Collection {
    Collection::new("conditional-url")
        .admin(
            CollectionAdmin::new()
                .live_preview(
                    LivePreview::new()
                        .url(PreviewUrl::Function(Function::new(conditional_url_url))),
                )
                .preview(conditional_url_preview),
        )
        .frontend_url(conditional_url_frontend_url)
        .field(text("title"))
        .field(checkbox("enabled"))
        .versions(false)
}

// Not ported yet: live-preview/collections/ConditionalURL.ts:9
//
// ({ frontendURL }) => frontendURL
fn conditional_url_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented(
        "live-preview/collections/ConditionalURL.ts:9",
    ))
}

// Not ported yet: live-preview/collections/ConditionalURL.ts:11
//
// (_doc, { frontendURL }) => frontendURL
fn conditional_url_preview(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented(
        "live-preview/collections/ConditionalURL.ts:11",
    ))
}

// Not ported yet: live-preview/collections/ConditionalURL.ts:13
//
// ({ doc }) => (doc?.enabled ? '/live-preview/static' : null)
fn conditional_url_frontend_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented(
        "live-preview/collections/ConditionalURL.ts:13",
    ))
}
