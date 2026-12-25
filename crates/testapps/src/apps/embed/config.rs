use std::env;

use cargohold::{Config, TypescriptConfig, richtext::lexical};

pub fn config(config: Config) -> Config {
    config
        .cookie_prefix("payload")
        .editor(lexical())
        .server_url(format!(
            "http://localhost:{}",
            env::var("PORT").unwrap_or_else(|_| "3000".into())
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
