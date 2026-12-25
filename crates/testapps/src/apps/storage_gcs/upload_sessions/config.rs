use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_gcs::{
    collections::users,
    upload_sessions::collections::{videos, videos_missing_bucket, videos_small_segments},
};

// Not ported yet: storage, storage-gcs/upload-sessions/config.ts:45
pub fn config(config: Config) -> Config {
    config
        .collection(videos::videos())
        .collection(videos_small_segments::videos_small_segments())
        .collection(videos_missing_bucket::videos_missing_bucket())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
