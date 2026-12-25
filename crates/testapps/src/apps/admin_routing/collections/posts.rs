use cargohold::{Collection, CollectionAdmin, FieldAdmin, FieldComponents, text};

pub fn posts() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(
            text("title").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/components/TitleField.js#TitleField".into()),
                ..FieldComponents::default()
            })),
        )
}
