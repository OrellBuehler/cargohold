use cargohold::{Config, TypescriptConfig};

use crate::apps::group_by::collections::{
    categories, media, no_groupable, pages, posts, relationships,
};

// Not ported yet: editor (lexicalEditor), group-by/config.ts:34
// Not ported yet: upload.transformers, group-by/config.ts:39
pub fn config(config: Config) -> Config {
    config
        .collection(pages::pages_collection())
        .collection(posts::posts_collection())
        .collection(categories::categories_collection())
        .collection(media::media_collection())
        .collection(relationships::relationships_collection())
        .collection(no_groupable::no_groupable_collection())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
