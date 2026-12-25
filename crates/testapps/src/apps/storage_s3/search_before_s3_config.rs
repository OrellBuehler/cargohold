use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_s3::collections::{media, users};

// Not ported yet: plugins (searchPlugin), storage-s3/searchBeforeS3.config.ts:30
// Not ported yet: storage, storage-s3/searchBeforeS3.config.ts:40
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
