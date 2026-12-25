use cargohold::Config;

use crate::apps::hierarchy::collections::automatic_contents;

pub fn config(config: Config) -> Config {
    config.collections(automatic_contents::automatic_contents_collections())
}
