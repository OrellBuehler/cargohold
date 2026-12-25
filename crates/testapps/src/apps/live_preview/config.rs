use cargohold::{
    AdminConfig, Breakpoint, Config, Function, LivePreview, Localization, PreviewUrl,
    TypescriptConfig, json,
};

use crate::apps::live_preview::{
    blocks::media_block,
    collections::{
        categories, collection_level_config, conditional_url, custom_live_preview, forbidden_url,
        media, open_by_default, pages, posts, ssr, ssr_autosave, static_url, tenants, users,
    },
    globals::{footer, header},
    utilities::format_live_preview_url,
};

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new().live_preview(
                LivePreview::new()
                    .breakpoints([
                        Breakpoint {
                            label: "Mobile".into(),
                            name: "mobile".into(),
                            width: json!(375),
                            height: json!(667),
                        },
                        Breakpoint {
                            label: "Desktop".into(),
                            name: "desktop".into(),
                            width: json!(1920),
                            height: json!(1080),
                        },
                    ])
                    .collections([
                        "pages",
                        "posts",
                        "ssr",
                        "ssr-autosave",
                        "custom-live-preview",
                    ])
                    .globals(["header", "footer"])
                    .url(PreviewUrl::Function(Function::new(
                        format_live_preview_url::format_live_preview_url,
                    ))),
            ),
        )
        .block(media_block::media_block())
        .collection(users::users())
        .collection(pages::pages())
        .collection(posts::posts())
        .collection(ssr::ssr())
        .collection(ssr_autosave::ssr_autosave())
        .collection(tenants::tenants())
        .collection(categories::categories())
        .collection(media::media())
        .collection(collection_level_config::collection_level_config())
        .collection(open_by_default::open_by_default())
        .collection(static_url::static_url_collection())
        .collection(custom_live_preview::custom_live_preview())
        .collection(conditional_url::conditional_url())
        .collection(forbidden_url::forbidden_url())
        .cors(["http://localhost:3000", "http://localhost:3001"])
        .csrf(["http://localhost:3000", "http://localhost:3001"])
        .global(header::header())
        .global(footer::footer())
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
