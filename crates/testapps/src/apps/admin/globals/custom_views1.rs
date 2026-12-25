use cargohold::{Global, GlobalAdmin, document, text};

pub fn custom_global_views1() -> Global {
    Global::new("custom-global-views-one")
        .admin(GlobalAdmin::new().components(document! {
            "views": {
                "edit": {
                    "default": {
                        "Component": "/components/views/CustomEdit/index.js#CustomEditView",
                    },
                },
            },
        }))
        .field(text("title"))
}
