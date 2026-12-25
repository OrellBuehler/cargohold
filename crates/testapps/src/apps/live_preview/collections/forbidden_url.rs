use cargohold::{Collection, CollectionAdmin, Function, LivePreview, PreviewUrl};

pub fn forbidden_url() -> Collection {
    Collection::new("forbidden-url")
        .admin(
            CollectionAdmin::new()
                .live_preview(LivePreview::new().url(PreviewUrl::Function(Function::new(
                    |_| "mailto:editor@example.com",
                ))))
                .preview(|_| "mailto:editor@example.com"),
        )
        .versions(false)
}
