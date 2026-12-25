use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_r2::{collections::users, upload_sessions::collections::videos};

// Not ported yet: storage, storage-r2/upload-sessions/config.ts:34
pub fn config(config: Config) -> Config {
    config
        .collection(videos::videos())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
