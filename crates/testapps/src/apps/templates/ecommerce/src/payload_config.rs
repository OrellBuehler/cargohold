use std::env;

use cargohold::{
    AdminConfig, Config, Dashboard, DashboardLayout, TypescriptConfig, Widget, WidgetInstance,
    WidgetWidth, document,
};

use crate::apps::templates::ecommerce::src::{
    collections::{categories, media, pages, users},
    globals::{footer, header},
};

// Not ported yet: db (mongooseAdapter), src/payload.config.ts:60
// Not ported yet: editor (lexicalEditor), src/payload.config.ts:63
// Not ported yet: plugins (seoPlugin), src/plugins/index.ts:23
// Not ported yet: plugins (formBuilderPlugin), src/plugins/index.ts:26
// Not ported yet: plugins (ecommercePlugin), src/plugins/index.ts:71
pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .components(document! { "beforeLogin": ["@/components/BeforeLogin#BeforeLogin"] })
                .dashboard(
                    Dashboard::new()
                        .widgets([Widget::new(
                            "getting-started",
                            "@/components/GettingStarted#GettingStarted",
                        )
                        .label("Getting Started")
                        .min_width(WidgetWidth::Full)])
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
                .user("users"),
        )
        .collection(users::users())
        .collection(pages::pages())
        .collection(categories::categories())
        .collection(media::media())
        .cors(["http://localhost:3000"])
        .global(header::header())
        .global(footer::footer())
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_else(|_| "".into()))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
