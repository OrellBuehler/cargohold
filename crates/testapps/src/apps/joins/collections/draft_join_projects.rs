use cargohold::{Collection, CollectionVersions, join, text};

pub fn draft_join_projects() -> Collection {
    Collection::new("draft-join-projects")
        .versions(CollectionVersions::new().drafts(true))
        .read_access(|_| true)
        .field(text("title"))
        .field(join(
            "documents",
            ["draft-join-articles", "draft-join-notes"],
            "project",
        ))
}
