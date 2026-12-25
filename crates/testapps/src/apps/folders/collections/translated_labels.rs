use cargohold::{
    Collection, CollectionAdmin, FieldAdmin, FieldComponents, I18n, Label, Labels, Position,
    document, relationship, text,
};

pub fn translated_labels() -> Collection {
    Collection::new("translated-labels")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(
            relationship("_h_payload-folders", "payload-folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .labels(Labels::new(
            Label::new(translated_labels_singular),
            Label::new(translated_labels_plural),
        ))
        .versions(false)
}

// Not ported yet: folders/collections/TranslatedLabels/index.ts:20
//
// ({ t }) => t('general:documents')
fn translated_labels_plural(_: I18n) -> String {
    String::new()
}

// Not ported yet: folders/collections/TranslatedLabels/index.ts:21
//
// ({ t }) => t('general:document')
fn translated_labels_singular(_: I18n) -> String {
    String::new()
}
