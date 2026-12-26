use cargohold::{
    AdminConfig, Collection, CollectionAdmin, Config, Dashboard, DashboardLayout, Global,
    GlobalAdmin, Hidden, HiddenArgs, ImageSize, LocaleConfig, Localization, SharpCollection,
    SyncFunction, TypescriptConfig, UploadConfig, WidgetInstance, WidgetWidth, document,
    js::{Js, Prop},
    plugins::seo::{SeoOptions, seo_plugin},
    richtext::lexical,
    sharp_transformer, text,
};

use crate::apps::a11y::{
    collections::{media, posts, users},
    globals::menu,
};

fn folder_collection() -> Collection {
    Collection::new("payload-folders")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name").required())
        .folders(true)
}

fn media_alt_collection() -> Collection {
    Collection::new("media-alt").upload(true)
}

fn workflow_menu() -> Global {
    Global::new("workflow-menu")
        .frontend_url(|_| "https://example.com/accessibility-post")
        .field(text("globalText"))
        .versions(false)
        .admin(
            GlobalAdmin::new().hidden(Hidden::Function(SyncFunction::new(|args: HiddenArgs| {
                !args.user.prop("email").starts_with("workflow-")
            }))),
        )
}

pub fn config(config: Config) -> Config {
    config
        .upload(
            UploadConfig::new().transformers([sharp_transformer().collection(
                "media",
                SharpCollection::new()
                    .crop(true)
                    .focal_point(true)
                    .variants([
                        ImageSize::new("thumbnail").height(200).width(200),
                        ImageSize::new("medium").height(800).width(800),
                        ImageSize::new("large").height(1200).width(1200),
                    ]),
            )]),
        )
        .admin(
            AdminConfig::new()
                .components(document! {
                    "providers": [
                        "../admin/components/CustomProviderServer/index.js#CustomProviderServer",
                        "../admin/components/CustomProvider/index.js#CustomProvider",
                    ],
                    "views": {
                        "BreadcrumbCurrentPage": {
                            "Component": "/components/BreadcrumbCurrentPage/index.js#BreadcrumbCurrentPage",
                            "path": "/breadcrumb-current-page",
                        },
                        "CustomResponseForm": {
                            "Component": "/components/CustomResponseForm/index.js#CustomResponseForm",
                            "path": "/custom-response-form",
                        },
                        "CustomIDModals": {
                            "Component": "/components/CustomIDModals/index.js#CustomIDModals",
                            "path": "/custom-modal-ids",
                        },
                        "FocusIndicatorsView": {
                            "Component": "/components/FocusIndicatorsView.js#FocusIndicatorsView",
                            "path": "/focus-indicators",
                        },
                        "StatusMessages": {
                            "Component": "/components/StatusMessages/index.js#StatusMessages",
                            "path": "/status-messages",
                        },
                    },
                })
                .dashboard(Dashboard::new().default_layout(DashboardLayout::Fixed(vec![
                    WidgetInstance {
                        widget_slug: "welcome".into(),
                        width: WidgetWidth::Full,
                        ..WidgetInstance::default()
                    },
                    WidgetInstance {
                        widget_slug: "collections".into(),
                        width: WidgetWidth::Full,
                        ..WidgetInstance::default()
                    },
                    WidgetInstance {
                        data: Some(document! {
                            "relatedCollection": "posts",
                            "sortField": "removedField",
                            "title": "Contrast query error",
                        }),
                        widget_slug: "collection-query".into(),
                        width: WidgetWidth::Medium,
                    },
                    WidgetInstance {
                        widget_slug: "upload-dropzone".into(),
                        width: WidgetWidth::Small,
                        ..WidgetInstance::default()
                    },
                    WidgetInstance {
                        widget_slug: "activity".into(),
                        width: WidgetWidth::Full,
                        ..WidgetInstance::default()
                    },
                ]))),
        )
        .collection(users::users_collection())
        .collection(folder_collection())
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .collection(media_alt_collection())
        .editor(lexical())
        .global(menu::menu_global())
        .global(workflow_menu())
        .index_sortable_fields(true)
        .localization(Localization::new(
            vec![
                LocaleConfig::new("en", "English"),
                LocaleConfig::new("es", "Spanish"),
                LocaleConfig::new("fr", "French"),
            ],
            "en",
        ))
        .plugin(seo_plugin(SeoOptions::new().globals(["menu"])))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
