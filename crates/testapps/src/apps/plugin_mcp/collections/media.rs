use cargohold::{AllowedUrl, Collection, PasteUrl, Upload, text};

pub fn media() -> Collection {
    Collection::new("media")
        .field(text("alt"))
        .upload(Upload::new().paste_url(PasteUrl {
            allow_list: vec![AllowedUrl {
                hostname: "127.0.0.1".into(),
                protocol: Some("http".into()),
                ..AllowedUrl::default()
            }],
        }))
        .versions(false)
}

// Not ported yet: upload.uploadInstructions, plugin-mcp/collections/Media.ts:23
pub fn dispatch_media() -> Collection {
    Collection::new("dispatch-media")
        .upload(true)
        .versions(false)
}
