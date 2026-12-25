use cargohold::{Collection, CollectionAdmin, CollectionVersions, text, textarea};

pub fn drafts_no_read_versions() -> Collection {
    Collection::new("drafts-no-read-versions")
        .read_versions_access(|_| false)
        .admin(
            CollectionAdmin::new()
                .default_columns(["title", "createdAt", "_status"])
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(textarea("description"))
        .versions(CollectionVersions::new().drafts(true))
}
