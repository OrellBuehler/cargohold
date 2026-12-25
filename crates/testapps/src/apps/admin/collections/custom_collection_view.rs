use cargohold::{Collection, CollectionAdmin, document, text};

pub fn custom_collection_view() -> Collection {
    Collection::new("custom-collection-view")
        .admin(CollectionAdmin::new().components(document! {
            "views": {
                "grid": {
                    "Component": "/components/views/CustomCollectionView/index.js#CustomCollectionView",
                    "path": "/grid",
                    "exact": true,
                },
                "gridClient": {
                    "Component": "/components/views/CustomCollectionView/Client.js#CustomCollectionViewClient",
                    "path": "/grid-client",
                    "exact": true,
                },
            },
        }))
        .field(text("title"))
        .versions(false)
}
