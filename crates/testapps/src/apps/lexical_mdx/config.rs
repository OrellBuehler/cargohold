use cargohold::{Collection, Config, TypescriptConfig, richtext::lexical, text};

use crate::apps::lexical_mdx::collections::{media, posts};

fn simple() -> Collection {
    Collection::new("simple")
        .field(text("text"))
        .versions(false)
}

// Not ported yet: upload.transformers, lexical-mdx/config.ts:19
pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(simple())
        .collection(media::media_collection())
        .cors(["http://localhost:3000", "http://localhost:3001"])
        .editor(lexical())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
