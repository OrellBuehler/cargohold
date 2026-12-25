use cargohold::{Collection, CollectionAdmin, CollectionVersions, document, text};

pub fn drafts_with_custom_unpublish() -> Collection {
    Collection::new("drafts-with-custom-unpublish")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "edit": {
                        "UnpublishButton": "/elements/CustomUnpublishButton/index.js#CustomUnpublishButton",
                    },
                })
                .use_as_title("title"),
        )
        .field(text("title").required())
        .versions(CollectionVersions::new().drafts(true))
}
