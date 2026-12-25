use cargohold::{AllowedUrl, Collection, PasteUrl, Upload, field, json, rich_text, upload};

pub fn uploads1() -> Collection {
    Collection::new("uploads-1")
        .upload(
            Upload::new()
                .static_dir("collections/Upload1/uploads")
                .paste_url(PasteUrl {
                    allow_list: vec![AllowedUrl {
                        protocol: Some("http".into()),
                        hostname: "localhost".into(),
                        port: Some("4000".into()),
                        ..AllowedUrl::default()
                    }],
                }),
        )
        .field(
            upload("hasManyUpload", "uploads-2")
                .filter_options(field("mimeType").is_in(json!(["image/png", "application/pdf"])))
                .has_many(true),
        )
        .field(
            upload("singleUpload", "uploads-2")
                .filter_options(field("mimeType").equals("image/png")),
        )
        .field(upload("hasManyThumbnailUpload", "admin-thumbnail-size").has_many(true))
        .field(upload("singleThumbnailUpload", "admin-thumbnail-size"))
        .field(rich_text("richText"))
        .versions(false)
}
