use cargohold::{Collection, CollectionAdmin, text, textarea};

pub fn posts() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(textarea("content"))
        .versions(false)
}
