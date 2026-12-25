use cargohold::{Config, TypescriptConfig, UploadConfig};

use crate::apps::storage_azure::collections::{media, media_with_prefix, users};

// Not ported yet: storage, storage-azure/streamingUploads.config.ts:31
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_prefix::media_with_prefix())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().use_temp_files(true))
}
