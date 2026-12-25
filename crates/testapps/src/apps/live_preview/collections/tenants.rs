use cargohold::{Collection, CollectionAdmin, text};

pub fn tenants() -> Collection {
    Collection::new("tenants")
        .read_access(|_| true)
        .create_access(|_| true)
        .update_access(|_| true)
        .delete_access(|_| true)
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["id", "clientURL"]),
        )
        .field(text("title").required())
        .field(text("clientURL").label("Client URL").required())
        .versions(false)
}
