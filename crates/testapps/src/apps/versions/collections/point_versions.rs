use cargohold::{Collection, CollectionVersions, point, text};

pub fn point_versions() -> Collection {
    Collection::new("point-versions")
        .authorship(false)
        .field(text("title"))
        .field(point("point"))
        .versions(CollectionVersions::new().drafts(true).max_per_doc(30))
}
