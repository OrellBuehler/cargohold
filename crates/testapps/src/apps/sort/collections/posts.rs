use cargohold::{Collection, CollectionAdmin, group, number, text};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text"))
        .field(number("number"))
        .field(number("number2"))
        .field(group("group").field(text("text")).field(number("number")))
        .versions(false)
}
