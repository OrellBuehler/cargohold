use cargohold::{Collection, CollectionAdmin, Labels, row, text};

pub fn custom_row_id() -> Collection {
    Collection::new("custom-row-id")
        .admin(CollectionAdmin::new().use_as_title("id"))
        .field(row().field(text("id")))
        .labels(Labels::new("Custom Row ID", "Custom Row IDs"))
        .versions(false)
}
