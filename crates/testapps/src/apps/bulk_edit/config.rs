use cargohold::{Config, TypescriptConfig};

use crate::apps::bulk_edit::collections::{posts, restricted_tabs, tabs};

pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(tabs::tabs_collection())
        .collection(restricted_tabs::restricted_tabs_collection())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
