use cargohold::{Autosave, Collection, CollectionAdmin, CollectionVersions, Drafts, Labels, text};

pub fn autosave_with_draft_validate() -> Collection {
    Collection::new("autosave-with-validate-posts")
        .labels(Labels::new(
            "Autosave with Draft Validate",
            "Autosave with Draft Validate",
        ))
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["title", "subtitle", "createdAt", "_status"]),
        )
        .versions(CollectionVersions::new().max_per_doc(35).drafts(
            Drafts::new().validate(true).autosave(Autosave {
                interval: Some(250),
                ..Autosave::default()
            }),
        ))
        .field(text("title").required())
}
