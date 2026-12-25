use cargohold::{Collection, CollectionAdmin, text};

pub fn tags() -> Collection {
    Collection::new("tags")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .tags(true)
        .field(text("name").required())
}
