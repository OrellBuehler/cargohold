use cargohold::{
    Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig, richtext::lexical,
    sharp_transformer,
};

use crate::apps::group_by::collections::{
    categories, media, no_groupable, pages, posts, relationships,
};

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
        .upload(
            UploadConfig::new().transformers([sharp_transformer().collection(
                "media",
                SharpCollection::new()
                    .crop(true)
                    .focal_point(true)
                    .variants([
                        ImageSize::new("thumbnail").height(200).width(200),
                        ImageSize::new("medium").height(800).width(800),
                        ImageSize::new("large").height(1200).width(1200),
                    ]),
            )]),
        )
}
