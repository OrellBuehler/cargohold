use cargohold::{Config, LocaleConfig, Localization};

use crate::apps::joins_polymorphic_memberships::collections;

pub fn config(config: Config) -> Config {
    config
        .collection(collections::topics())
        .collection(collections::articles())
        .collection(collections::draft_articles())
        .collection(collections::notes())
        .collection(collections::media())
        .collection(collections::media_articles())
        .collection(collections::media_notes())
        .collection(collections::section_articles())
        .localization(Localization::new(
            vec![
                LocaleConfig::new("en", "English"),
                LocaleConfig::new("es", "Spanish"),
            ],
            "en",
        ))
}
