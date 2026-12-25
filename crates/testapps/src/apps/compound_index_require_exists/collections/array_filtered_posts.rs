use cargohold::{Collection, CompoundIndex, array, text};

pub fn array_filtered_posts() -> Collection {
    Collection::new("compound-existence-array-filtered-posts")
        .field(text("tenant").required())
        .field(text("code"))
        .field(array("items").field(text("gate")))
        .index(
            CompoundIndex::new()
                .fields(["tenant", "code"])
                .require_exists(["items.gate"])
                .unique(true),
        )
}
