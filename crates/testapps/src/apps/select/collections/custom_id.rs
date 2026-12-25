use cargohold::{Collection, number, text};

pub fn custom_id() -> Collection {
    Collection::new("custom-ids")
        .field(number("id"))
        .field(text("text"))
        .versions(false)
}
