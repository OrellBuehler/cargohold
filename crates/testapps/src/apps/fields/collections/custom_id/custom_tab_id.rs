use cargohold::{Collection, CollectionAdmin, Labels, tabs, text, unnamed_tab};

pub fn custom_tab_id() -> Collection {
    Collection::new("custom-tab-id")
        .admin(CollectionAdmin::new().use_as_title("id"))
        .field(tabs().tab(unnamed_tab("Tab 1").field(text("id"))))
        .labels(Labels::new("Custom Tab ID", "Custom Tab IDs"))
        .versions(false)
}
