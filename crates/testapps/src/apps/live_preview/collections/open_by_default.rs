use std::env;

use cargohold::{Collection, CollectionAdmin, LivePreview, PreviewUrl, js::Js, text};

pub fn open_by_default() -> Collection {
    Collection::new("open-by-default")
        .admin(
            CollectionAdmin::new()
                .description("Live Preview opens automatically on first visit via `openByDefault`.")
                .use_as_title("title")
                .live_preview(
                    LivePreview::new()
                        .open_by_default(true)
                        .url(PreviewUrl::Url(format!(
                            "http://localhost:{}/live-preview",
                            env::var("PORT").ok().truthy_or("3000").to_text()
                        ))),
                ),
        )
        .read_access(|_| true)
        .field(text("title"))
        .versions(false)
}
