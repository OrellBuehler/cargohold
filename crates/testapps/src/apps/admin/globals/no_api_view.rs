use cargohold::{Global, GlobalAdmin, document};

pub fn global_no_api_view() -> Global {
    Global::new("global-no-api-view")
        .label("No API View")
        .admin(GlobalAdmin::new().components(document! {
            "views": {
                "edit": { "api": { "tab": { "condition": false } } },
            },
        }))
        .versions(false)
}
