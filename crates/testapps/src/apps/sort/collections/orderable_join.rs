use cargohold::{Collection, CollectionAdmin, document, group, join, text};

pub fn orderable_join_collection() -> Collection {
    Collection::new("orderable-join")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .components(document! { "beforeList": ["/Seed.tsx#Seed"] }),
        )
        .field(text("title"))
        .field(join("orderableJoinField1", "orderable", "orderableField").orderable(true))
        .field(join("orderableJoinField2", "orderable", "orderableField").orderable(true))
        .field(join("nonOrderableJoinField", "orderable", "orderableField"))
        .field(
            group("group")
                .field(join("orderableJoinField", "orderable", "orderableField").orderable(true)),
        )
        .versions(false)
}
