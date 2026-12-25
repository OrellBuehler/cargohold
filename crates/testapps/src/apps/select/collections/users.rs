use cargohold::{Collection, CollectionAdmin, number, text};

pub fn users_collection() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
        .field(text("name").default_value("Payload dev"))
        .field(number("number").default_value(42))
        .versions(false)
}
