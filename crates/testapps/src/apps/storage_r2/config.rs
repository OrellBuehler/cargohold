use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_r2::collections::{
    media, media_client, media_container, media_with_prefix, users,
};

// Not ported yet: storage, storage-r2/config.ts:48
// Not ported yet: upload.transformers, storage-r2/config.ts:70
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_client::media_client())
        .collection(media_container::media_container())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
