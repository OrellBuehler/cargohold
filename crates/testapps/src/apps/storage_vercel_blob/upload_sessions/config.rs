use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_vercel_blob::{collections::users, upload_sessions::collections::videos};

// Not ported yet: storage, storage-vercel-blob/upload-sessions/config.ts:27
pub fn config(config: Config) -> Config {
    config
        .collection(videos::videos())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
