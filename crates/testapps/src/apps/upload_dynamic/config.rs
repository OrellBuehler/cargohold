use cargohold::{Config, Localization, TypescriptConfig};

use crate::apps::upload_dynamic::collections::{
    dynamic_media, public_cloud_media, restricted_dynamic_media, versioned_cloud_media,
    versioned_dynamic_media,
};

// Not ported yet: plugins (cloudStoragePlugin), upload-dynamic/config.ts:40
// Not ported yet: upload.transformers, upload-dynamic/config.ts:57
pub fn config(config: Config) -> Config {
    config
        .collection(dynamic_media::dynamic_media())
        .collection(public_cloud_media::public_cloud_media())
        .collection(restricted_dynamic_media::restricted_dynamic_media())
        .collection(versioned_dynamic_media::versioned_dynamic_media())
        .collection(versioned_cloud_media::versioned_cloud_media())
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
