use cargohold::{Collection, CollectionVersions, Drafts, text};

pub fn drafts_with_validate() -> Collection {
    Collection::new("draft-with-validate-posts")
        .field(text("title").required())
        .versions(CollectionVersions::new().drafts(Drafts::new().validate(true)))
}
