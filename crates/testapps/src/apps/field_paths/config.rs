use cargohold::{Config, TypescriptConfig};

use crate::apps::field_paths::collections::field_paths;

pub fn config(config: Config) -> Config {
    config
        .collection(field_paths::field_paths())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
