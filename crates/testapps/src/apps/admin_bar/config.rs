use cargohold::{Config, TypescriptConfig};

use crate::apps::admin_bar::collections::{media, posts};

// Not ported yet: upload.transformers, admin-bar/config.ts:17
pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(media::media_collection())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
