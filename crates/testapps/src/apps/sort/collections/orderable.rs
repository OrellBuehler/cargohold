use cargohold::{Collection, CollectionAdmin, document, field, relationship, text};

pub fn orderable_collection() -> Collection {
    Collection::new("orderable")
        .update_access(|_| field("title").not_equals("Fixed position"))
        .admin(
            CollectionAdmin::new()
                .components(document! { "beforeList": ["/Seed.tsx#Seed"] })
                .use_as_title("title"),
        )
        .field(text("title"))
        .field(relationship("orderableField", "orderable-join").localized())
        .orderable(true)
        .versions(false)
}
