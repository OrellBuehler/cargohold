use cargohold::{Collection, text};

pub fn versions_disabled_collection() -> Collection {
    Collection::new("versions-disabled-collection")
        .read_versions_access(|_| true)
        .field(text("title"))
        .versions(false)
}
