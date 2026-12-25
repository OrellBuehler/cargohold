use cargohold::{Collection, text};

pub fn collection2() -> Collection {
    Collection::new("collection-2")
        .field(text("name"))
        .versions(false)
}
