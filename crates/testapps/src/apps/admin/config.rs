use std::env;

use cargohold::{
    AdminConfig, AdminMeta, AdminRoutes, Config, I18nOptions, ImageSize, Label, LivePreview,
    LocaleConfig, Localization, PreviewUrl, SharpCollection, TypescriptConfig, UploadConfig,
    document, js::Js, sharp_transformer,
};

use crate::apps::admin::{
    collections::{
        array, base_list_filter, custom_collection_view, custom_document_controls, custom_fields,
        custom_list_drawer, custom_views1, custom_views2, disable_bulk_edit,
        disable_copy_to_locale, disable_duplicate, edit_menu_items, format_doc_url, fully_featured,
        geo, group1_a, group1_b, group2_a, group2_b, hidden, list_drawer, list_view_select_api,
        localized, no_api_view, no_timestamps, not_in_view, placeholder, posts, reorder_tabs,
        upload, upload_two, use_as_title_group_field, users, virtuals, with300_documents,
    },
    globals::{
        custom_document_controls as globals_custom_document_controls,
        custom_views1 as globals_custom_views1, custom_views2 as globals_custom_views2, global,
        group1_a as globals_group1_a, group1_b as globals_group1_b, hidden as globals_hidden,
        no_api_view as globals_no_api_view, not_in_view as globals_not_in_view, settings,
    },
};

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .components(document! {
                    "actions": ["/components/actions/AdminButton/index.js#AdminButton"],
                    "afterDashboard": [
                        "/components/AfterDashboard/index.js#AfterDashboard",
                        "/components/AfterDashboardClient/index.js#AfterDashboardClient",
                        "/components/DashboardStatus/index.js#DashboardStatus",
                    ],
                    "afterNav": ["/components/AfterNav/index.js#AfterNav"],
                    "afterNavLinks": ["/components/AfterNavLinks/index.js#AfterNavLinks"],
                    "beforeLogin": ["/components/BeforeLogin/index.js#BeforeLogin"],
                    "beforeNav": ["/components/BeforeNav/index.js#BeforeNav"],
                    "beforeNavLinks": ["/components/BeforeNavLinks/index.js#BeforeNavLinks"],
                    "graphics": {
                        "Icon": "/components/graphics/Icon.js#Icon",
                        "Logo": "/components/graphics/Logo.js#Logo",
                    },
                    "header": ["/components/CustomHeader/index.js#CustomHeader"],
                    "logout": { "Button": "/components/Logout/index.js#Logout" },
                    "providers": [
                        "/components/CustomProviderServer/index.js#CustomProviderServer",
                        "/components/CustomProvider/index.js#CustomProvider",
                    ],
                    "settingsMenu": [
                        "/components/SettingsMenuItems/Item1.tsx#SettingsMenuItem1",
                        "/components/SettingsMenuItems/Item2.tsx#SettingsMenuItem2",
                    ],
                    "sidebar": {
                        "tabs": {
                            "order": ["nav", "custom-tab-2"],
                            "items": [
                                {
                                    "slug": "custom-tab",
                                    "components": {
                                        "Content": {
                                            "clientProps": {
                                                "content": "Example folders tab content.",
                                                "heading": "Folders",
                                            },
                                            "path": "/components/CustomTab.js#CustomTab",
                                        },
                                        "Icon": "@payloadcms/ui#FolderIcon",
                                    },
                                    "label": "Folders",
                                },
                                {
                                    "slug": "custom-tab-2",
                                    "components": {
                                        "Content": {
                                            "clientProps": {
                                                "content": "Example settings tab content.",
                                                "heading": "Settings",
                                            },
                                            "path": "/components/CustomTab.js#CustomTab",
                                        },
                                        "Icon": {
                                            "clientProps": { "size": 24 },
                                            "path": "@payloadcms/ui#GearIcon",
                                        },
                                    },
                                    "label": "Settings",
                                },
                            ],
                        },
                    },
                    "views": {
                        "ButtonShowcase": {
                            "Component": "/components/views/ButtonStyles/index.js#ButtonStyles",
                            "path": "/button-styles",
                        },
                        "collections": {
                            "Component": "/components/views/CustomView/index.js#CustomView",
                            "path": "/collections",
                        },
                        "CustomDefaultView": {
                            "Component": "/components/views/CustomDefault/index.js#CustomDefaultView",
                            "path": "/custom-default-view",
                        },
                        "CustomMinimalView": {
                            "Component": "/components/views/CustomMinimal/index.js#CustomMinimalView",
                            "meta": { "title": "Custom Root View Meta Title" },
                            "path": "/custom-minimal-view",
                        },
                        "CustomNestedView": {
                            "Component": "/components/views/CustomViewNested/index.js#CustomNestedView",
                            "exact": true,
                            "path": "/custom-view/nested-view",
                        },
                        "CustomView": {
                            "Component": "/components/views/CustomView/index.js#CustomView",
                            "exact": true,
                            "path": "/custom-view",
                            "strict": true,
                        },
                        "CustomViewWithParam": {
                            "Component": "/components/views/CustomViewWithParam/index.js#CustomViewWithParam",
                            "path": "/custom-param/:id",
                        },
                        "ProtectedCustomNestedView": {
                            "Component": "/components/views/CustomProtectedView/index.js#CustomProtectedView",
                            "exact": true,
                            "path": "/public-custom-view/protected-nested-view",
                        },
                        "PublicCustomView": {
                            "Component": "/components/views/CustomView/index.js#CustomView",
                            "exact": true,
                            "path": "/public-custom-view",
                            "strict": true,
                        },
                        "SearchParamsView": {
                            "Component": "/components/views/SearchParamsView/index.js#SearchParamsView",
                            "path": "/search-params",
                        },
                        "TooltipShowcase": {
                            "Component": "/components/views/TooltipShowcase/index.js#TooltipShowcase",
                            "path": "/tooltip-showcase",
                        },
                    },
                })
                .dependencies(document! {
                    "myTestComponent": {
                        "type": "component",
                        "clientProps": { "test": "hello" },
                        "path": "/components/TestComponent.js#TestComponent",
                    },
                })
                .live_preview(
                    LivePreview::new()
                        .collections(["reorder-tabs", "edit-menu-items"])
                        .url(PreviewUrl::Url(format!(
                            "http://localhost:{}",
                            env::var("PORT").ok().truthy_or("3000").to_text()
                        ))),
                )
                .meta(
                    AdminMeta::new()
                        .title_suffix("- Custom Title Suffix")
                        .other(document! {
                            "description": "This is a custom meta description",
                            "icons": [
                                {
                                    "type": "image/png",
                                    "rel": "icon",
                                    "url": "/custom-favicon-dark.png",
                                },
                                {
                                    "type": "image/png",
                                    "media": "(prefers-color-scheme: dark)",
                                    "rel": "icon",
                                    "url": "/custom-favicon-light.png",
                                },
                            ],
                            "openGraph": {
                                "description": "This is a custom OG description",
                                "title": "This is a custom OG title",
                            },
                        }),
                )
                .routes(AdminRoutes {
                    inactivity: "/custom-inactivity".into(),
                    logout: "/custom-logout".into(),
                    ..AdminRoutes::default()
                }),
        )
        .collection(upload::upload_collection())
        .collection(upload_two::upload_two_collection())
        .collection(posts::posts())
        .collection(users::users())
        .collection(hidden::collection_hidden())
        .collection(not_in_view::collection_not_in_view())
        .collection(no_api_view::collection_no_api_view())
        .collection(custom_document_controls::collection_custom_document_controls())
        .collection(custom_views1::custom_views1())
        .collection(custom_views2::custom_views2())
        .collection(custom_collection_view::custom_collection_view())
        .collection(reorder_tabs::reorder_tabs())
        .collection(custom_fields::custom_fields())
        .collection(group1_a::collection_group1_a())
        .collection(group1_b::collection_group1_b())
        .collection(group2_a::collection_group2_a())
        .collection(group2_b::collection_group2_b())
        .collection(geo::geo())
        .collection(array::array_collection())
        .collection(disable_duplicate::disable_duplicate())
        .collection(disable_copy_to_locale::disable_copy_to_locale())
        .collection(edit_menu_items::edit_menu_items())
        .collection(format_doc_url::format_doc_url())
        .collection(base_list_filter::base_list_filter())
        .collection(with300_documents::with300_documents())
        .collection(list_drawer::list_drawer())
        .collection(placeholder::placeholder())
        .collection(use_as_title_group_field::use_as_title_group_field())
        .collection(disable_bulk_edit::disable_bulk_edit())
        .collection(custom_list_drawer::custom_list_drawer())
        .collection(list_view_select_api::list_view_select_api())
        .collection(virtuals::virtuals())
        .collection(no_timestamps::no_timestamps_collection())
        .collection(localized::localized())
        .collection(fully_featured::fully_featured())
        .global(globals_hidden::global_hidden())
        .global(globals_not_in_view::global_not_in_view())
        .global(globals_no_api_view::global_no_api_view())
        .global(global::global())
        .global(globals_custom_document_controls::global_custom_document_controls())
        .global(globals_custom_views1::custom_global_views1())
        .global(globals_custom_views2::custom_global_views2())
        .global(globals_group1_a::global_group1_a())
        .global(globals_group1_b::global_group1_b())
        .global(settings::settings())
        .i18n(I18nOptions {
            translations: [(
                "en".to_string(),
                document! { "general": { "dashboard": "Home" } },
            )]
            .into(),
            ..I18nOptions::default()
        })
        .localization(Localization::new(
            vec![
                LocaleConfig::new(
                    "es",
                    Label::languages([("en", "Spanish"), ("es", "Español")]),
                ),
                LocaleConfig::new(
                    "en",
                    Label::languages([("en", "English"), ("es", "Inglés")]),
                ),
            ],
            "en",
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new().transformers([sharp_transformer().collection(
                "uploads",
                SharpCollection::new().variants([ImageSize::new("thumbnail").height(100).width(100)]),
            )]),
        )
}
