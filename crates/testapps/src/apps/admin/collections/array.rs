use cargohold::{Collection, array, text};

pub fn array_collection() -> Collection {
    Collection::new("array")
        .field(array("array").field(text("text")))
        .versions(false)
}
