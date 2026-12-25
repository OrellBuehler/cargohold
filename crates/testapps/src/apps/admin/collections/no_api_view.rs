use cargohold::{Collection, CollectionAdmin, Labels, document};

// Not ported yet: a function in data, admin/collections/NoApiView.ts:12
pub fn collection_no_api_view() -> Collection {
    Collection::new("collection-no-api-view")
        .labels(Labels::new("No API View", "No API View"))
        .admin(CollectionAdmin::new().components(document! {
            "views": {
                "edit": { "api": { "tab": { "condition": { "$function": true } } } },
            },
        }))
        .versions(false)
}
