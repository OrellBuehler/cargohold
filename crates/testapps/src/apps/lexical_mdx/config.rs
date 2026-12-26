use std::env;

use cargohold::{
    Collection, Config, Cors, ImageSize, Origins, SharpCollection, TypescriptConfig, UploadConfig,
    js::Js, richtext::lexical, sharp_transformer, text,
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
        .cors(Cors {
            origins: Origins::List(vec![
                format!(
                    "http://localhost:{}",
                    env::var("PORT").ok().truthy_or("3000").to_text()
                ),
                "http://localhost:3001".to_string(),
            ]),
            headers: Vec::new(),
        })
        .editor(lexical())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
