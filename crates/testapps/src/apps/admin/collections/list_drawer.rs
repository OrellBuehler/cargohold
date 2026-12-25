use cargohold::{Collection, CollectionAdmin, document, number, text};

pub fn list_drawer() -> Collection {
    Collection::new("with-list-drawer")
        .admin(CollectionAdmin::new().components(document! {
            "beforeListTable": [{ "path": "/components/BeforeList/index.js#SelectPostsButton" }],
        }))
        .field(text("title"))
        .field(text("description"))
        .field(number("number"))
        .versions(false)
}
