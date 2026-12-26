use cargohold::{Config, TypescriptConfig, UploadConfig, richtext::lexical};

use crate::apps::group_by::collections::{
    categories, media, no_groupable, pages, posts, relationships,
};
use crate::apps::helpers::shared::media_sharp_transformer::media_sharp_transformer;

pub fn config(config: Config) -> Config {
    config
        .collection(pages::pages_collection())
        .collection(posts::posts_collection())
        .collection(categories::categories_collection())
        .collection(media::media_collection())
        .collection(relationships::relationships_collection())
        .collection(no_groupable::no_groupable_collection())
        .editor(lexical())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([media_sharp_transformer("media")]))
}
