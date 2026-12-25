use cargohold::{
    Collection, CollectionAdmin, FieldAdmin, FieldComponents, rich_text, richtext::lexical, text,
};

pub fn lexical_custom_cell() -> Collection {
    Collection::new("lexical-custom-cell")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["title", "richTextField", "createdAt"]),
        )
        .field(
            text("title")
                .required()
                .admin(FieldAdmin::new().components(FieldComponents {
                    cell: Some("./components/CustomCell.js#CustomCell".into()),
                    ..FieldComponents::default()
                })),
        )
        .field(
            rich_text("richTextField")
                .editor(lexical())
                .admin(FieldAdmin::new().components(FieldComponents {
                    cell: Some("./components/CustomCell.js#CustomCell".into()),
                    ..FieldComponents::default()
                })),
        )
        .versions(false)
}
