use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_azure::{
    collections::users,
    upload_sessions::collections::{videos, videos_missing_container},
};

// Not ported yet: storage, storage-azure/upload-sessions/config.ts:30
pub fn config(config: Config) -> Config {
    config
        .collection(videos::videos())
        .collection(videos_missing_container::videos_missing_container())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
