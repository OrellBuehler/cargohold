use cargohold::{Config, TypescriptConfig, console_email};

pub fn config(config: Config) -> Config {
    config
        .email(console_email())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
