use cargohold::{Collection, CollectionAdmin, LivePreview, PreviewUrl, text};

pub fn static_url_collection() -> Collection {
    Collection::new("static-url")
        .admin(
            CollectionAdmin::new().live_preview(
                LivePreview::new().url(PreviewUrl::Url("/live-preview/static".into())),
            ),
        )
        .field(text("title"))
        .versions(false)
}
