use cargohold::{
    Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig, sharp_transformer,
};

use crate::apps::admin_bar::collections::{media, posts};

pub fn config(config: Config) -> Config {
    config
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
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
