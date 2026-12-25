use cargohold::{AllowedUrl, Collection, CollectionAdmin, PasteUrl, Upload, text};

pub fn uploads2() -> Collection {
    Collection::new("uploads-2")
        .upload(
            Upload::new()
                .static_dir("collections/Upload2/uploads")
                .paste_url(PasteUrl {
                    allow_list: vec![AllowedUrl {
                        protocol: Some("https".into()),
                        hostname: "some-example-website.com".into(),
                        pathname: Some("/images/*".into()),
                        port: Some("".into()),
                        search: Some("".into()),
                    }],
                }),
        )
        .admin(CollectionAdmin::new().enable_rich_text_relationship(false))
        .field(text("prefix").required())
        .field(text("title"))
        .versions(false)
}
