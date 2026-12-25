use cargohold::{Collection, folder_field, tag_field, text};

pub fn media() -> Collection {
    Collection::new("media")
        .read_access(|_| true)
        .field(text("alt").required())
        .field(folder_field("folders"))
        .field(tag_field("tags"))
        .upload(true)
}
