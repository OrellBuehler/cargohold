use cargohold::{Collection, text};

pub fn media_with_always_insert_fields() -> Collection {
    Collection::new("media-with-always-insert-fields")
        .upload(true)
        .field(text("alt").label("Alt Text"))
        .versions(false)
}
