use cargohold::{Global, GlobalAdmin, document};

// Not ported yet: a function in data, admin/globals/NoApiView.ts:9
pub fn global_no_api_view() -> Global {
    Global::new("global-no-api-view")
        .label("No API View")
        .admin(GlobalAdmin::new().components(document! {
            "views": {
                "edit": { "api": { "tab": { "condition": { "$function": true } } } },
            },
        }))
        .versions(false)
}
