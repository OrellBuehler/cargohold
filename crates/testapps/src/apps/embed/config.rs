use std::env;

use cargohold::{Config, TypescriptConfig};

// Not ported yet: editor (lexicalEditor), embed/config.ts:21
pub fn config(config: Config) -> Config {
    config
        .cookie_prefix("payload")
        .server_url(format!(
            "http://localhost:{}",
            env::var("PORT").unwrap_or_else(|_| "3000".into())
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
