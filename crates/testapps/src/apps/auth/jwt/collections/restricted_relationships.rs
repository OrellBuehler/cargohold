use cargohold::{Collection, checkbox, field, text};

pub fn restricted_relationships() -> Collection {
    Collection::new("restricted-relationships")
        .read_access(|_| field("isPublic").equals(true))
        .field(checkbox("isPublic").default_value(true))
        .field(text("publicField"))
        .field(text("privateField").read_access(|_| false))
}
