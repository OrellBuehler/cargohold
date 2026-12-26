use std::env;

use cargohold::{Config, TypescriptConfig, js::Js, richtext::lexical};

pub fn config(config: Config) -> Config {
    config
        .cookie_prefix("payload")
        .editor(lexical())
        .server_url(format!(
            "http://localhost:{}",
            env::var("PORT").ok().truthy_or("3000").to_text()
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
