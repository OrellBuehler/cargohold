use cargohold::{Config, TypescriptConfig};

use crate::apps::field_access_context::{
    collections::{children, parents},
    globals::access_context_global,
};

pub fn config(config: Config) -> Config {
    config
        .collection(parents::parents())
        .collection(children::children())
        .global(access_context_global::access_context_global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
