use cargohold::{Autosave, Collection, CollectionAdmin, CollectionVersions, Drafts, Labels, text};

pub fn autosave_with_draft_button_posts() -> Collection {
    Collection::new("autosave-with-draft-button-posts")
        .labels(Labels::new(
            "Autosave with Draft Button Post",
            "Autosave with Draft Button Posts",
        ))
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["title", "subtitle", "createdAt", "_status"]),
        )
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                show_save_draft_button: true,
                interval: Some(1000),
            })),
        )
        .field(text("title").required())
}
