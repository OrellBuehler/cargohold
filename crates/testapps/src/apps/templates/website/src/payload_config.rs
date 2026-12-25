use std::env;

use cargohold::{
    AdminConfig, Breakpoint, Collection, CollectionAdmin, Config, Dashboard, DashboardLayout,
    Error, JobAccess, Jobs, LivePreview, Req, Result, TypescriptConfig, Widget, WidgetInstance,
    WidgetWidth, document, json, text,
};

use crate::apps::templates::website::src::{
    collections::{categories, media, pages, posts, users},
    footer::config as footer_config,
    header::config,
};

fn folders() -> Collection {
    Collection::new("folders")
        .folders(true)
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name").required().label("Folder Name"))
}

// Not ported yet: src/payload.config.ts:113
//
// ({ req }: { req: PayloadRequest }): boolean => {
//   // Allow logged in users to execute this endpoint (default)
//   if (req.user) return true
//
//   const secret = process.env.CRON_SECRET
//   if (!secret) return false
//
//   // If there is no logged in user, then check
//   // for the Vercel Cron secret to be present as an
//   // Authorization header:
//   const authHeader = req.headers.get('authorization')
//   return authHeader === `Bearer ${secret}`
// }
fn run(_: Req) -> Result<bool> {
    Err(Error::not_implemented("src/payload.config.ts:113"))
}

// Not ported yet: editor (lexicalEditor), src/payload.config.ts:75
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
        .collection(folders())
        .collection(pages::pages())
        .collection(posts::posts())
        .collection(media::media())
        .collection(categories::categories())
        .collection(users::users())
        .cors(["http://localhost:3000"])
        .global(config::header())
        .global(footer_config::footer())
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_else(|_| "".into()))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .jobs(Jobs::new().access(JobAccess::new().run(run)))
}
