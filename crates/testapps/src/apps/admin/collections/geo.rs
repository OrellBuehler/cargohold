use cargohold::{Collection, CollectionAdmin, document, point};

pub fn geo() -> Collection {
    Collection::new("geo")
        .admin(CollectionAdmin::new().components(document! {
            "views": {
                "edit": {
                    "api": {
                        "actions": [
                            "/components/actions/CollectionAPIButton/index.js#CollectionAPIButton",
                        ],
                    },
                    "default": {
                        "actions": [
                            "/components/actions/CollectionEditButton/index.js#CollectionEditButton",
                        ],
                    },
                },
                "list": {
                    "actions": [
                        "/components/actions/CollectionListButton/index.js#CollectionListButton",
                    ],
                },
            },
        }))
        .field(point("point"))
        .versions(false)
}
