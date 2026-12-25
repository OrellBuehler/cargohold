use cargohold::{Collection, CollectionAdmin, number, text};

pub fn video() -> Collection {
    Collection::new("videos")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(number("id").required())
        .field(text("title"))
        .versions(false)
}
