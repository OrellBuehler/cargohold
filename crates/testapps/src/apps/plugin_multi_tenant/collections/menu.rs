use cargohold::{
    Collection, CollectionAdmin, FieldAdmin, array, checkbox, relationship, text, textarea,
};

pub fn menu() -> Collection {
    Collection::new("food-menu")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Tenant Globals"),
        )
        .field(text("title").label("Title").required())
        .field(textarea("description"))
        .field(
            array("menuItems")
                .label("Menu Items")
                .field(
                    relationship("menuItem", "food-items")
                        .label("Menu Item")
                        .required()
                        .admin(
                            FieldAdmin::new()
                                .description("Automatically filtered by selected tenant"),
                        ),
                )
                .field(checkbox("active")),
        )
        .versions(false)
}
