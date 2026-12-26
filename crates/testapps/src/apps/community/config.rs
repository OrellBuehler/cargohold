use cargohold::{Config, TypescriptConfig, UploadConfig, richtext::lexical};

use crate::apps::{
    community::{
        collections::{media, posts},
        globals::menu,
    },
    helpers::shared::media_sharp_transformer::media_sharp_transformer,
};

pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .editor(lexical())
        .global(menu::menu_global())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([media_sharp_transformer("media")]))
}
