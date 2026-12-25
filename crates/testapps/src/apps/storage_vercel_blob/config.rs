use cargohold::{Config, TypescriptConfig};

use crate::apps::storage_vercel_blob::collections::{
    media, media_with_always_insert_fields, media_with_direct_access, media_with_dynamic_prefix,
    media_with_prefix, users,
};

// Not ported yet: storage, storage-vercel-blob/config.ts:54
// Not ported yet: upload.transformers, storage-vercel-blob/config.ts:83
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_always_insert_fields::media_with_always_insert_fields())
        .collection(media_with_direct_access::media_with_direct_access())
        .collection(media_with_dynamic_prefix::media_with_dynamic_prefix())
        .collection(media_with_prefix::media_with_prefix())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
