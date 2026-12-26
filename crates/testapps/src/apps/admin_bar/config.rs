use cargohold::{Config, TypescriptConfig, UploadConfig};

use crate::apps::admin_bar::collections::{media, posts};
use crate::apps::helpers::shared::media_sharp_transformer::media_sharp_transformer;

pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([media_sharp_transformer("media")]))
}
