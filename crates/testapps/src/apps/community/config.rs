use cargohold::{Config, TypescriptConfig, richtext::lexical};

use crate::apps::community::{
    collections::{media, posts},
    globals::menu,
};

// Not ported yet: upload.transformers, _community/config.ts:34
pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .editor(lexical())
        .global(menu::menu_global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
