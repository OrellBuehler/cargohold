use cargohold::{Config, TypescriptConfig};

use crate::apps::{
    helpers::shared::storage_emulators::s3_storage,
    storage_s3::collections::{media, users},
};

// Not ported yet: plugins (searchPlugin), storage-s3/searchBeforeS3.config.ts:30
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(users::users())
        .storage([s3_storage().collection("media", true)])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
