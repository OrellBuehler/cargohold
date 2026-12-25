use cargohold::{Config, Localization, TypescriptConfig};

use crate::apps::file_versioning::collections::{
    converted_media, draft_media, localized_media, media, plain_media, transformed_media,
    trash_media,
};

// Not ported yet: upload.transformers, file-versioning/config.ts:59
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(draft_media::draft_media())
        .collection(localized_media::localized_media())
        .collection(transformed_media::transformed_media())
        .collection(converted_media::converted_media())
        .collection(trash_media::trash_media())
        .collection(plain_media::plain_media())
        .localization(Localization::new(vec!["en".into(), "de".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
