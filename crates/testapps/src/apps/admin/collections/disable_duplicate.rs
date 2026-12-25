use cargohold::{Collection, text};

pub fn disable_duplicate() -> Collection {
    Collection::new("disable-duplicate")
        .disable_duplicate(true)
        .field(text("title"))
        .versions(false)
}
