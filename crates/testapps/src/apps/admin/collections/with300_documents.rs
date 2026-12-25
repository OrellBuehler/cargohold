use cargohold::{Collection, CollectionAdmin, relationship, text};

pub fn with300_documents() -> Collection {
    Collection::new("with300documents")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text"))
        .field(relationship("selfRelation", "with300documents"))
        .versions(false)
}
