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
            Label::new(|i18n: I18n| i18n.t("general:document")),
            Label::new(|i18n: I18n| i18n.t("general:documents")),
        ))
        .versions(false)
}
