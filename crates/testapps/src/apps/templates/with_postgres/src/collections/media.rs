use cargohold::{Collection, text};

pub fn media() -> Collection {
    Collection::new("media")
        .read_access(|_| true)
        .field(text("alt").required())
        .upload(true)
}
