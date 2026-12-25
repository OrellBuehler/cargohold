use cargohold::{
    Collection, CollectionAdmin, Function, LivePreview, PreviewUrl, UrlArgs, checkbox,
    js::{Js, Prop},
    text,
};

pub fn conditional_url() -> Collection {
    Collection::new("conditional-url")
        .admin(
            CollectionAdmin::new()
                .live_preview(LivePreview::new().url(PreviewUrl::Function(Function::new(
                    |args: UrlArgs| args.frontend_url.string(),
                ))))
                .preview(|args: UrlArgs| args.frontend_url.string()),
        )
        .frontend_url(|args: UrlArgs| {
            if args.data.prop("enabled").is_truthy() {
                Some("/live-preview/static".into())
            } else {
                None
            }
        })
        .field(text("title"))
        .field(checkbox("enabled"))
        .versions(false)
}
