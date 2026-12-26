use cargohold::{
    Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig, sharp_transformer,
};

use crate::apps::email::{
    collections::{media, posts},
    globals::menu,
};

// Not ported yet: email (nodemailerAdapter), email/config.ts:25
pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .global(menu::menu_global())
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
