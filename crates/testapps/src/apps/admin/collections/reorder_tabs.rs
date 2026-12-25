use cargohold::{Collection, CollectionAdmin, document, text};

pub fn reorder_tabs() -> Collection {
    Collection::new("reorder-tabs")
        .admin(CollectionAdmin::new().components(document! {
            "views": {
                "edit": {
                    "default": { "tab": { "order": 100 } },
                    "api": { "tab": { "order": 0 } },
                    "test": {
                        "path": "/test",
                        "Component": "/components/views/CustomEdit/index.js#CustomEditView",
                        "tab": { "label": "Test", "href": "/test", "order": 50 },
                    },
                },
            },
        }))
        .field(text("title"))
}
