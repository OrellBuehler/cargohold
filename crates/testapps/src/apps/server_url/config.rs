use std::env;

use cargohold::{AdminConfig, Config, TypescriptConfig};

// Not ported yet: editor (lexicalEditor), server-url/config.ts:20
pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(false))
        .server_url(format!(
            "http://localhost:{}",
            env::var("PORT").unwrap_or_else(|_| "3000".into())
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
