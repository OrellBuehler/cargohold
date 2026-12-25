use std::env;

use cargohold::{Collection, CollectionAdmin, LivePreview, PreviewUrl, text};

pub fn collection_level_config() -> Collection {
    Collection::new("collection-level-config")
        .admin(
            CollectionAdmin::new()
                .description(
                    "Live Preview is enabled on this collection's own config, not \
        the root config.",
                )
                .use_as_title("title")
                .live_preview(LivePreview::new().url(PreviewUrl::Url(format!(
                    "http://localhost:{}/live-preview",
                    env::var("PORT").unwrap_or_else(|_| "3000".into())
                )))),
        )
        .read_access(|_| true)
        .field(text("title"))
        .versions(false)
}
