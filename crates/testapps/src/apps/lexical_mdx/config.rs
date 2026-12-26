use cargohold::{Collection, Config, TypescriptConfig, UploadConfig, richtext::lexical, text};

use crate::apps::helpers::shared::media_sharp_transformer::media_sharp_transformer;
use crate::apps::lexical_mdx::collections::{media, posts};

fn simple() -> Collection {
    Collection::new("simple")
        .field(text("text"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(simple())
        .collection(media::media_collection())
        .cors(["http://localhost:3000", "http://localhost:3001"])
        .editor(lexical())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([media_sharp_transformer("media")]))
}
