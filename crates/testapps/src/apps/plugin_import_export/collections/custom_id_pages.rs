use cargohold::{Collection, CollectionAdmin, text};

pub fn custom_id_pages() -> Collection {
    Collection::new("custom-id-pages")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("id").required())
        .field(text("title").required())
        .versions(false)
}
