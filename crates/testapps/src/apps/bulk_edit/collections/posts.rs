use cargohold::{
    Block, Collection, CollectionAdmin, CollectionVersions, FieldAdmin, FieldComponents,
    Pagination, array, blocks, group, text, textarea,
};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .versions(CollectionVersions::new().drafts(true))
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["id", "title", "description", "_status"])
                .pagination(Pagination {
                    default_limit: 5,
                    limits: vec![5, 10, 15],
                }),
        )
        .field(text("title"))
        .field(textarea("description"))
        .field(
            text("fieldWithBeforeInputA1")
                .label("Field With Before Input A1")
                .admin(FieldAdmin::new().components(FieldComponents {
                    before_input: vec!["/components/BeforeInputA.js#BeforeInputA".into()],
                    ..FieldComponents::default()
                })),
        )
        .field(
            text("fieldWithBeforeInputA2")
                .label("Field With Before Input A2")
                .admin(FieldAdmin::new().components(FieldComponents {
                    before_input: vec!["/components/BeforeInputA.js#BeforeInputA".into()],
                    ..FieldComponents::default()
                })),
        )
        .field(
            text("fieldWithBeforeInputB")
                .label("Field With Before Input B")
                .admin(FieldAdmin::new().components(FieldComponents {
                    before_input: vec!["/components/BeforeInputB.js#BeforeInputB".into()],
                    ..FieldComponents::default()
                })),
        )
        .field(
            text("fieldWithCustomField")
                .label("Field With Custom Field")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some("/components/CustomField.js#CustomField".into()),
                    ..FieldComponents::default()
                })),
        )
        .field(
            text("fieldWithCustomLabel")
                .label("Field With Custom Label")
                .admin(FieldAdmin::new().components(FieldComponents {
                    label: Some("/components/CustomLabel.js#CustomLabel".into()),
                    ..FieldComponents::default()
                })),
        )
        .field(text("defaultValueField").default_value("This is a default value"))
        .field(
            group("group")
                .field(text("defaultValueField").default_value("This is a default value"))
                .field(text("title")),
        )
        .field(
            array("array")
                .admin(FieldAdmin::new().init_collapsed(true))
                .field(text("optional"))
                .field(array("innerArrayOfFields").field(text("innerOptional")))
                .field(text("noRead").read_access(|_| false))
                .field(text("noUpdate").update_access(|_| false)),
        )
        .field(blocks("blocks").block(text_block()))
        .field(text("noRead").read_access(|_| false))
        .field(text("noUpdate").update_access(|_| false))
}

fn text_block() -> Block {
    Block::new("textBlock").field(text("textFieldForBlock"))
}
