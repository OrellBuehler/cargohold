use cargohold::{
    Access, AccessArgs, Config, Endpoint, Error, Function, LlmInstructions, LocaleConfig,
    Localization, Req, Response, Result, TypescriptConfig,
};

use crate::apps::plugin_mcp::{
    collections::{
        field_types, media, modified_prompts, pages, posts, products, returned_resources, rolls,
        users,
    },
    globals::site_settings,
};

// Not ported yet: plugin-mcp/config.ts:31
//
// () => Response.json({ status: 'ok' })
fn get_health_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("plugin-mcp/config.ts:31"))
}

// Not ported yet: plugin-mcp/config.ts:64
//
// ({ req }) => req.user?.email === devUser.email
fn access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("plugin-mcp/config.ts:64"))
}

// Not ported yet: plugins, plugin-mcp/config.ts:66
// Not ported yet: plugins (mcpPlugin), plugin-mcp/config.ts:90
pub fn config(config: Config) -> Config {
    config
        .endpoint(Endpoint::get("/health", get_health_handler))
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
            access: Some(Function::new(access)),
            ..LlmInstructions::default()
        })
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
