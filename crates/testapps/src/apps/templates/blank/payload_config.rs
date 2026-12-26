use std::env;

use cargohold::{
    AdminConfig, Config, LocaleConfig, Localization, TypescriptConfig, UploadConfig, mongodb,
    plugins::mcp::{McpOptions, mcp_plugin},
    richtext::lexical,
    sharp_transformer,
};

use crate::apps::templates::blank::collections::{folders, media, tags, users};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(users::users())
        .collection(media::media())
        .collection(folders::folders())
        .collection(tags::tags())
        .editor(lexical())
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .db(mongodb(env::var("DATABASE_URL").unwrap_or_default()))
        .localization(
            Localization::new(vec![LocaleConfig::new("en", "English")], "en").fallback(true),
        )
        .plugin(mcp_plugin(McpOptions::new()))
        .upload(UploadConfig::new().transformers([sharp_transformer()]))
}
