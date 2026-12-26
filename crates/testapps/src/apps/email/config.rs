use cargohold::{Config, TypescriptConfig, UploadConfig};

use crate::apps::email::{
    collections::{media, posts},
    globals::menu,
};
use crate::apps::helpers::shared::media_sharp_transformer::media_sharp_transformer;

// Not ported yet: email (nodemailerAdapter), email/config.ts:25
pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .global(menu::menu_global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([media_sharp_transformer("media")]))
}
