use cargohold::{Collection, text};

pub fn first_users() -> Collection {
    Collection::new("first-users")
        .auth(true)
        .field(text("restrictedField").read_access(|_| false))
}
