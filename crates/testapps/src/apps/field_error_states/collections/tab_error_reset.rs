use cargohold::{Collection, CollectionAdmin, tab, tabs, text};

pub fn tab_error_reset() -> Collection {
    Collection::new("tab-error-reset")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(
            tabs().tab(
                tab("errorTab")
                    .field(text("requiredInTab").required())
                    .label("Error Tab"),
            ),
        )
        .versions(false)
}
