use cargohold::{Config, TypescriptConfig, console_email};

use crate::apps::email::{
    collections::{media, posts},
    globals::menu,
};

// Not ported yet: upload.transformers, email/config.ts:31
pub fn config(config: Config) -> Config {
    config
        .email(console_email())
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .global(menu::menu_global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
