use cargohold::{Collection, CollectionAdmin, document, text};

pub fn edit_menu_items() -> Collection {
    Collection::new("edit-menu-items")
        .admin(CollectionAdmin::new().components(document! {
            "edit": {
                "editMenuItems": [
                    {
                        "path": "/components/EditMenuItems/index.js#EditMenuItems",
                    },
                    {
                        "path": "/components/EditMenuItemsServer/index.js#EditMenuItemsServer",
                    },
                ],
            },
        }))
        .field(text("title"))
        .versions(false)
}
