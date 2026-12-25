use cargohold::{Collection, CollectionAdmin, CollectionVersions, document, text};

pub fn collection_custom_document_controls() -> Collection {
    Collection::new("custom-document-controls")
        .admin(
            CollectionAdmin::new().components(
                document! { "edit": { "Status": "/components/Status/index.tsx#Status" } },
            ),
        )
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}
