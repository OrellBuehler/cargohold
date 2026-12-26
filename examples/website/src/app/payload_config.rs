use std::env;

use cargohold::{
    AdminConfig, Breakpoint, Collection, CollectionAdmin, Config, Cors, Dashboard, DashboardLayout,
    ImageSize, JobAccess, Jobs, LivePreview, Origins, Req, SharpCollection, TypescriptConfig,
    UploadConfig, Widget, WidgetInstance, WidgetWidth, document,
    js::{Header, Js},
    json,
    plugins::{
        form_builder::{FormBuilderOptions, form_builder_plugin},
        nested_docs::{NestedDocsOptions, nested_docs_plugin},
        redirects::{RedirectsOptions, redirects_plugin},
        search::{SearchOptions, search_plugin},
        seo::{SeoOptions, seo_plugin},
    },
    postgres, sharp_transformer, text,
};

use crate::app::{
    collections::{categories, media, pages, posts, users},
    fields::default_lexical,
    footer::config as footer_config,
    header::config,
    migrations, plugins,
    search::before_sync,
    utilities::get_url,
};

fn folders() -> Collection {
    Collection::new("folders")
        .folders(true)
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name").required().label("Folder Name"))
}

fn run_2(req: Req) -> bool {
    if req.user.is_some() {
        return true;
    }
    let secret = env::var("CRON_SECRET").ok();
    if !secret.is_truthy() {
        return false;
    }
    let auth_header = req.headers.header("authorization");
    auth_header.is(format!("Bearer {}", secret.to_text()))
}

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .components(document! { "beforeLogin": ["@/components/BeforeLogin"] })
                .dashboard(
                    Dashboard::new()
                        .widgets([
                            Widget::new("getting-started", "@/components/GettingStarted")
                                .label("Getting Started")
                                .min_width(WidgetWidth::Full),
                        ])
                        .default_layout(DashboardLayout::Fixed(vec![
                            WidgetInstance {
                                widget_slug: "welcome".into(),
                                width: WidgetWidth::Full,
                                ..WidgetInstance::default()
                            },
                            WidgetInstance {
                                widget_slug: "getting-started".into(),
                                width: WidgetWidth::Full,
                                ..WidgetInstance::default()
                            },
                            WidgetInstance {
                                widget_slug: "activity".into(),
                                width: WidgetWidth::Full,
                                ..WidgetInstance::default()
                            },
                            WidgetInstance {
                                widget_slug: "collections".into(),
                                width: WidgetWidth::Full,
                                ..WidgetInstance::default()
                            },
                        ])),
                )
                .user("users")
                .live_preview(LivePreview::new().breakpoints([
                    Breakpoint {
                        label: "Mobile".into(),
                        name: "mobile".into(),
                        width: json!(375),
                        height: json!(667),
                    },
                    Breakpoint {
                        label: "Tablet".into(),
                        name: "tablet".into(),
                        width: json!(768),
                        height: json!(1024),
                    },
                    Breakpoint {
                        label: "Desktop".into(),
                        name: "desktop".into(),
                        width: json!(1440),
                        height: json!(900),
                    },
                ])),
        )
        .editor(default_lexical::default_lexical())
        .db(postgres(env::var("DATABASE_URL").unwrap_or_default())
            .migrations(migrations::all())
            .migration_dir("src/app/migrations"))
        .collection(folders())
        .collection(pages::pages())
        .collection(posts::posts())
        .collection(media::media())
        .collection(categories::categories())
        .collection(users::users())
        .cors(Cors {
            origins: Origins::List(
                [get_url::get_server_side_url().string()]
                    .into_iter()
                    .flatten()
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<String>>(),
            ),
            headers: Vec::new(),
        })
        .global(config::header())
        .global(footer_config::footer())
        .plugin(redirects_plugin(
            RedirectsOptions::new()
                .collections(["pages", "posts"])
                .overrides(plugins::redirects_overrides),
        ))
        .plugin(nested_docs_plugin(
            NestedDocsOptions::new()
                .collections(["categories"])
                .generate_url(plugins::generate_url),
        ))
        .plugin(seo_plugin(
            SeoOptions::new().generate_title(plugins::generate_title),
        ))
        .plugin(form_builder_plugin(
            FormBuilderOptions::new()
                .field("payment", false)
                .form_overrides(plugins::forms_overrides),
        ))
        .plugin(search_plugin(
            SearchOptions::new()
                .collections(["posts"])
                .before_sync(before_sync::before_sync_with_search)
                .search_overrides(plugins::search_overrides),
        ))
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("web/src/payload-types.ts"))
        .upload(
            UploadConfig::new().transformers([sharp_transformer().collection(
                "media",
                SharpCollection::new().focal_point(true).variants([
                    ImageSize::new("thumbnail").width(300),
                    ImageSize::new("square").width(500).height(500),
                    ImageSize::new("small").width(600),
                    ImageSize::new("medium").width(900),
                    ImageSize::new("large").width(1400),
                    ImageSize::new("xlarge").width(1920),
                    ImageSize::new("og").width(1200).height(630).crop("center"),
                ]),
            )]),
        )
        .jobs(Jobs::new().access(JobAccess::new().run(run_2)))
}
