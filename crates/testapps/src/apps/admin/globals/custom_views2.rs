use cargohold::{Global, GlobalAdmin, document, text};

pub fn custom_global_views2() -> Global {
    Global::new("custom-global-views-two")
        .admin(GlobalAdmin::new().components(document! {
            "views": {
                "edit": {
                    "api": {
                        "tab": {
                            "Component": {
                                "path": "/components/CustomTabComponent/index.js#CustomTabComponent",
                                "clientProps": { "label": "Custom Tab Component Default View" },
                            },
                        },
                    },
                    "default": {
                        "Component": "/components/views/CustomEditDefault/index.js#CustomDefaultEditView",
                    },
                    "myCustomView": {
                        "Component": "/components/views/CustomTabLabel/index.js#CustomTabLabelView",
                        "tab": { "href": "/custom-tab-view", "label": "Custom" },
                        "path": "/custom-tab-view",
                    },
                    "myCustomViewWithCustomTab": {
                        "Component": {
                            "path": "/components/views/CustomTabComponent/index.js#CustomTabComponentView",
                            "clientProps": { "label": "Custom Tab Component" },
                        },
                        "tab": {
                            "Component": {
                                "path": "/components/CustomTabComponent/index.js#CustomTabComponent",
                                "clientProps": { "label": "Custom Tab Component" },
                            },
                        },
                        "path": "/custom-tab-component",
                    },
                    "versions": {
                        "Component": "/components/views/CustomVersions/index.js#CustomVersionsView",
                    },
                },
            },
        }))
        .field(text("title"))
}
