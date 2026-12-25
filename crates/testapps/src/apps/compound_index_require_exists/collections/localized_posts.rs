use cargohold::{Collection, CollectionVersions, CompoundIndex, text};

pub fn localized_posts() -> Collection {
    Collection::new("compound-existence-localized-posts")
        .field(text("tenant").required())
        .field(text("slug").localized())
        .index(
            CompoundIndex::new()
                .fields(["tenant", "slug"])
                .require_exists(["slug"])
                .unique(true),
        )
        .versions(CollectionVersions::new().drafts(true))
}
