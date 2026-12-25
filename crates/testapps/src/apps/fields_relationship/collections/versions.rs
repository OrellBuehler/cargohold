use cargohold::{Collection, CollectionAdmin, CollectionVersions, relationship, text};

pub fn versions() -> Collection {
    Collection::new("versioned-relationship-field")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(relationship("relationshipField", ["collection-1"]).has_many(true))
        .field(relationship(
            "relatedVersionedDoc",
            "versioned-relationship-field",
        ))
        .versions(CollectionVersions::new().drafts(true))
}
