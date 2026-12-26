use std::env;

use cargohold::{Collection, CollectionAdmin, LivePreview, PreviewUrl, js::Js, text};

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
                    env::var("PORT").ok().truthy_or("3000").to_text()
                )))),
        )
        .read_access(|_| true)
        .field(text("title"))
        .versions(false)
}
