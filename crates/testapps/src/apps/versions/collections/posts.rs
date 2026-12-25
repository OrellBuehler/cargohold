use cargohold::{Collection, relationship};

pub fn posts() -> Collection {
    Collection::new("posts")
        .field(relationship("relationToAutosaves", "autosave-posts"))
        .field(relationship("relationToVersions", "version-posts"))
        .field(relationship("relationToDrafts", "draft-posts"))
        .versions(false)
}
