use cargohold::{Collection, CollectionAdmin, number, text};

pub fn users() -> Collection {
    Collection::new("users")
        .auth(true)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .read_access(|_| true)
        .field(text("name"))
        .field(number("limit"))
        .versions(false)
}
