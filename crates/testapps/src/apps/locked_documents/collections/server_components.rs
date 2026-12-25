use cargohold::{Collection, CollectionAdmin, FieldAdmin, FieldComponents, rich_text, text};

pub fn server_components_collection() -> Collection {
    Collection::new("server-components")
        .admin(CollectionAdmin::new().use_as_title("customTextServer"))
        .field(
            text("customTextServer").admin(
                FieldAdmin::new().components(FieldComponents {
                    field: Some(
                        "/collections/Posts/fields/CustomTextFieldServer.tsx#CustomTextFieldServer"
                            .into(),
                    ),
                    ..FieldComponents::default()
                }),
            ),
        )
        .field(rich_text("richText"))
        .versions(false)
}
