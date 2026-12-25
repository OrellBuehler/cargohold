use cargohold::{Config, Localization, TypescriptConfig};

use crate::apps::compound_index_require_exists::collections::{
    array_filtered_posts, localized_posts, posts,
};

pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts())
        .collection(localized_posts::localized_posts())
        .collection(array_filtered_posts::array_filtered_posts())
        .localization(Localization::new(vec!["en".into(), "de".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
