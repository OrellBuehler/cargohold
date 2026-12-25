use cargohold::{Collection, CollectionAdmin, number, text};

pub fn podcast() -> Collection {
    Collection::new("podcasts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(number("id").required())
        .field(text("title"))
        .versions(false)
}
