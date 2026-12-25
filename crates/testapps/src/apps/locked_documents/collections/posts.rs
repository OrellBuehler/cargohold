use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, DocumentLocks, FieldAdmin, FieldComponents,
    date, document, rich_text, text,
};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(
            CollectionAdmin::new()
                .use_as_title("text")
                .default_columns(["text", "createdAt", "updatedAt", "_status"]),
        )
        .lock_documents(DocumentLocks { duration: 180 })
        .field(text("text"))
        .field(rich_text("richText"))
        .field(
            date("documentLoaded").label("Document loaded").admin(
                FieldAdmin::new()
                    .date(document! { "displayFormat": "yyyy-MM-dd HH:mm:ss" })
                    .read_only(true)
                    .components(FieldComponents {
                        field: Some(
                            "/collections/Posts/fields/DocumentLoaded.tsx#DocumentLoaded".into(),
                        ),
                        ..FieldComponents::default()
                    }),
            ),
        )
        .versions(CollectionVersions::new().drafts(true))
}
