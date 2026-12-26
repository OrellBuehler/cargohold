use cargohold::{
    Collection, Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig,
    richtext::lexical, sharp_transformer, text,
};

use crate::apps::lexical_mdx::collections::{media, posts};

fn simple() -> Collection {
    Collection::new("simple")
        .field(text("text"))
        .versions(false)
}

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
        .collection(simple())
        .collection(media::media_collection())
        .cors(["http://localhost:3000", "http://localhost:3001"])
        .editor(lexical())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
