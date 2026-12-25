use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_vercel_blob::{
    client_uploads::collections::media_container,
    collections::{media, media_with_prefix, users},
};

// Not ported yet: storage, storage-vercel-blob/client-uploads/config.ts:30
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_container::media_container())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
