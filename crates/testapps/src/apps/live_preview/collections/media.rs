use cargohold::{Collection, text};

pub fn media() -> Collection {
    Collection::new("media")
        .upload(true)
        .read_access(|_| true)
        .create_access(|_| true)
        .field(text("alt").required())
        .versions(false)
}
