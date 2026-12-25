use cargohold::{Collection, upload};

pub fn media_container() -> Collection {
    Collection::new("media-container")
        .field(upload("files", "media").has_many(true))
        .versions(false)
}
