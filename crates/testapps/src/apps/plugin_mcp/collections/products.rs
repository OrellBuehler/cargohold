use cargohold::{Collection, number, text, textarea};

pub fn products() -> Collection {
    Collection::new("products")
        .field(text("title"))
        .field(textarea("description"))
        .field(number("price"))
        .versions(false)
}
