use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_vercel_blob::{
    client_uploads::collections::media_container,
    collections::{media, media_with_composite_prefixes, users},
};

// Not ported yet: storage, storage-vercel-blob/client-uploads/config.compositePrefixes.ts:30
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_container::media_container())
        .collection(media_with_composite_prefixes::media_with_composite_prefixes())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
