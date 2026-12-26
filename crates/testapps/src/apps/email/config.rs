use cargohold::{Config, TypescriptConfig, UploadConfig, console_email};

use crate::apps::{
    email::{
        collections::{media, posts},
        globals::menu,
    },
    helpers::shared::media_sharp_transformer::media_sharp_transformer,
};

pub fn config(config: Config) -> Config {
    config
        .email(console_email())
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .global(menu::menu_global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([media_sharp_transformer("media")]))
}
