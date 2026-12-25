use cargohold::{Collection, CollectionAdmin, text};

pub fn default_columns() -> Collection {
    Collection::new("default-columns")
        .admin(CollectionAdmin::new().default_columns([
            "id",
            "field1",
            "field2",
            "defaultColumnField",
        ]))
        .enable_query_presets(true)
        .field(text("field1"))
        .field(text("field2"))
        .field(text("field3"))
        .field(text("field4"))
        .field(text("field5"))
        .field(text("field6"))
        .field(text("field7"))
        .field(text("defaultColumnField"))
        .versions(false)
}
