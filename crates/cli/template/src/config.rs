use std::env;

use cargohold::{
    AdminConfig, Config, Localization, TypescriptConfig, UploadConfig,
    plugins::mcp::{McpOptions, mcp_plugin},
    postgres,
    richtext::lexical,
    sharp_transformer,
};

use crate::{collections, migrations};

pub fn config() -> Config {
    let secret = env::var("PAYLOAD_SECRET").unwrap_or_default();
    let url = env::var("DATABASE_URL").unwrap_or_default();
    let database = postgres(url).migrations(migrations::all());
    Config::new(secret, database)
        .admin(AdminConfig::new().user("users"))
        .collection(collections::users())
        .collection(collections::media())
        .collection(collections::folders())
        .collection(collections::tags())
        .editor(lexical())
        .plugin(mcp_plugin(McpOptions::new()))
        .upload(UploadConfig::new().transformers([sharp_transformer()]))
        .localization(Localization::new(vec!["en".into()], "en").fallback(true))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
