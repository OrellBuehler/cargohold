use cargohold::{Collection, CollectionAdmin, relationship, text};

pub fn relationships() -> Collection {
    Collection::new("relationships")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Tenant Collections"),
        )
        .field(text("title").required())
        .field(relationship("relationship", "relationships"))
        .versions(false)
}
