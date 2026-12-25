use std::env;

use cargohold::{
    AdminConfig, Breakpoint, Collection, CollectionAdmin, Config, Dashboard, DashboardLayout,
    JobAccess, Jobs, LivePreview, Req, TypescriptConfig, Widget, WidgetInstance, WidgetWidth,
    document,
    js::{Header, Js},
    json, text,
};

use crate::apps::templates::website::src::{
    collections::{categories, media, pages, posts, users},
    fields::default_lexical,
    footer::config as footer_config,
    header::config,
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

// Not ported yet: db (mongooseAdapter), src/payload.config.ts:76
// Not ported yet: plugins (redirectsPlugin), src/plugins/index.ts:20
// Not ported yet: plugins (nestedDocsPlugin), src/plugins/index.ts:42
// Not ported yet: plugins (seoPlugin), src/plugins/index.ts:46
// Not ported yet: plugins (formBuilderPlugin), src/plugins/index.ts:49
// Not ported yet: plugins (searchPlugin), src/plugins/index.ts:75
// Not ported yet: upload.transformers, src/payload.config.ts:109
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
        .collection(folders())
        .collection(pages::pages())
        .collection(posts::posts())
        .collection(media::media())
        .collection(categories::categories())
        .collection(users::users())
        .cors(["http://localhost:3000"])
        .global(config::header())
        .global(footer_config::footer())
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .jobs(Jobs::new().access(JobAccess::new().run(run_2)))
}
