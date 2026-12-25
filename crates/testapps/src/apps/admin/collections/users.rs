use cargohold::{Collection, CollectionAdmin, FieldAdmin, Position, text};

pub fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
        .field(text("textField"))
        .field(text("sidebarField").admin(FieldAdmin::new().position(Position::Sidebar)))
        .versions(false)
}
