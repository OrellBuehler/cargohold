use cargohold::{Collection, text};

pub fn relations() -> Collection {
    Collection::new("relations")
        .field(text("title").required())
        .versions(false)
}
