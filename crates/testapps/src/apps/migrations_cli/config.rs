use cargohold::{Config, TypescriptConfig};

pub fn config(config: Config) -> Config {
    config.typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
