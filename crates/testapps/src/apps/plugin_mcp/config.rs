use cargohold::{
    AccessArgs, Config, Endpoint, Function, LlmInstructions, LocaleConfig, Localization,
    TypescriptConfig,
    js::{Js, Prop},
    json, json_response,
};
use http::StatusCode;

use crate::apps::plugin_mcp::{
    collections::{
        field_types, media, modified_prompts, pages, posts, products, returned_resources, rolls,
        users,
    },
    globals::site_settings,
    rbac::test_rbac_plugin,
    tools::{injecting_plugin, mcp},
};

pub fn config(config: Config) -> Config {
    config
        .endpoint(Endpoint::get("/health", |_| {
            json_response(StatusCode::OK, &json!({ "status": "ok" }))
        }))
        .collection(users::users())
        .collection(media::media())
        .collection(media::dispatch_media())
        .collection(posts::posts())
        .collection(products::products())
        .collection(rolls::rolls())
        .collection(modified_prompts::modified_prompts())
        .collection(returned_resources::returned_resources())
        .collection(pages::pages())
        .collection(field_types::field_types())
        .localization(
            Localization::new(
                vec![
                    LocaleConfig::new("en", "English"),
                    LocaleConfig::new("es", "Spanish"),
                    LocaleConfig::new("fr", "French"),
                ],
                "en",
            )
            .fallback(true),
        )
        .global(site_settings::site_settings())
        .llm_instructions(LlmInstructions {
            access: Some(Function::new(|args: AccessArgs| {
                args.req.user.prop("email").is("dev@payloadcms.com")
            })),
            ..LlmInstructions::default()
        })
        .plugin(test_rbac_plugin())
        .plugin(injecting_plugin("before"))
        .plugin(mcp())
        .plugin(injecting_plugin("after"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
