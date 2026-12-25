use cargohold::{Collection, CompoundIndex, group, text};

pub fn posts() -> Collection {
    Collection::new("compound-existence-posts")
        .field(text("tenant").required())
        .field(text("slug"))
        .field(text("code"))
        .field(text("gate"))
        .field(group("metadata").field(text("code")))
        .index(
            CompoundIndex::new()
                .fields(["tenant", "slug"])
                .require_exists(["slug"])
                .unique(true),
        )
        .index(
            CompoundIndex::new()
                .fields(["tenant", "code"])
                .require_exists(["gate"])
                .unique(true),
        )
        .index(
            CompoundIndex::new()
                .fields(["tenant", "metadata.code"])
                .require_exists(["metadata.code"])
                .unique(true),
        )
}
