use cargohold::{Collection, relationship};

pub fn singular() -> Collection {
    Collection::new("singular")
        .field(relationship("category", "categories"))
        .versions(false)
}
