use cargohold::{Collection, CollectionAdmin, relationship, text};

pub fn relationships_collection() -> Collection {
    Collection::new("relationships")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(relationship(
            "PolyHasOneRelationship",
            ["categories", "posts"],
        ))
        .field(relationship("PolyHasManyRelationship", ["categories", "posts"]).has_many(true))
        .field(relationship("MonoHasOneRelationship", "categories"))
        .field(relationship("MonoHasManyRelationship", "categories").has_many(true))
        .versions(false)
}
