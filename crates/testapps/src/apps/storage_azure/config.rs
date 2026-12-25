use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_azure::collections::{
    media, media_with_always_insert_fields, media_with_prefix, users,
};

// Not ported yet: storage, storage-azure/config.ts:49
// Not ported yet: upload.transformers, storage-azure/config.ts:25
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_always_insert_fields::media_with_always_insert_fields())
        .collection(media_with_prefix::media_with_prefix())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
