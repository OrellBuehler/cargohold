use cargohold::{Collection, CollectionAdmin, document, text};

pub fn custom_views2() -> Collection {
    Collection::new("custom-views-two")
        .admin(
            CollectionAdmin::new()
                .meta(document! { "title": "Custom Meta Title" })
                .components(document! {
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
                            "customViewWithParam": {
                                "Component": "/components/views/CustomTabWithParam/index.js#CustomTabWithParamView",
                                "tab": {
                                    "href": "/custom-param/123",
                                    "label": "Custom Param View",
                                },
                                "path": "/custom-param/:slug",
                            },
                            "default": {
                                "tab": { "label": "Custom Edit Label" },
                                "meta": { "title": "Custom Default Tab Meta Title" },
                            },
                            "myCustomView": {
                                "Component": "/components/views/CustomTabLabel/index.js#CustomTabLabelView",
                                "tab": {
                                    "href": "/custom-tab-view",
                                    "label": "Custom Tab Label",
                                },
                                "path": "/custom-tab-view",
                                "meta": { "title": "Custom Tab Meta Title" },
                            },
                            "myCustomViewWithCustomTab": {
                                "Component": "/components/views/CustomTabComponent/index.js#CustomTabComponentView",
                                "tab": {
                                    "Component": {
                                        "path": "/components/CustomTabComponent/index.js#CustomTabComponent",
                                        "clientProps": { "label": "Custom Tab Component" },
                                    },
                                },
                                "path": "/custom-tab-component",
                            },
                            "myCustomViewWithNestedPath": {
                                "Component": "/components/views/CustomTabNested/index.js#CustomNestedTabView",
                                "tab": {
                                    "href": "/custom-tab-component/nested-view",
                                    "label": "Custom Nested Tab View",
                                },
                                "path": "/custom-tab-component/nested-view",
                                "meta": { "title": "Custom Nested Meta Title" },
                            },
                            "versions": {
                                "Component": "/components/views/CustomVersions/index.js#CustomVersionsView",
                                "meta": { "title": "Custom Versions Tab Meta Title" },
                            },
                        },
                    },
                }),
        )
        .field(text("title"))
}
