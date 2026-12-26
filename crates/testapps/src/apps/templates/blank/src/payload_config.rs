use std::env;

use cargohold::{
    AdminConfig, Config, LocaleConfig, Localization, TypescriptConfig, UploadConfig,
    plugins::mcp::{McpOptions, mcp_plugin},
    richtext::lexical,
    sharp_transformer,
};

use crate::apps::templates::blank::src::collections::{folders, media, tags, users};

// Not ported yet: db (mongooseAdapter), src/payload.config.ts:30
pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(users::users())
        .collection(media::media())
        .collection(folders::folders())
        .collection(tags::tags())
        .editor(lexical())
        .plugin(mcp_plugin(McpOptions::new()))
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([sharp_transformer()]))
        .localization(
            Localization::new(vec![LocaleConfig::new("en", "English")], "en").fallback(true),
        )
}
