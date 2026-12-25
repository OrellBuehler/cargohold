use cargohold::{Collection, CollectionAdmin, group, number, text};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .create_access(|_| true)
        .update_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .field(text("text"))
        .field(text("localizedText").localized())
        .field(number("number"))
        .field(number("number2"))
        .field(text("shortText").max_length(5))
        .field(group("group").field(text("text")).field(number("number")))
        .trash(true)
}
