use cargohold::{Collection, CollectionAdmin, document, text};

pub fn custom_views1() -> Collection {
    Collection::new("custom-views-one")
        .admin(CollectionAdmin::new().components(document! {
            "Description": "/components/ViewDescription/index.js#ViewDescription",
            "views": {
                "edit": {
                    "root": {
                        "Component": "/components/views/CustomEdit/index.js#CustomEditView",
                    },
                },
            },
        }))
        .field(text("title"))
}
