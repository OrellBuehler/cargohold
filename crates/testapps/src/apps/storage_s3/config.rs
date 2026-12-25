use cargohold::{Config, TypescriptConfig, UploadConfig, document};

use crate::apps::storage_s3::collections::{
    media, media_with_always_insert_fields, media_with_direct_access, media_with_dynamic_prefix,
    media_with_prefix, media_with_signed_downloads, users,
};

// Not ported yet: storage, storage-s3/config.ts:52
// Not ported yet: upload.transformers, storage-s3/config.ts:109
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_always_insert_fields::media_with_always_insert_fields())
        .collection(media_with_direct_access::media_with_direct_access())
        .collection(media_with_dynamic_prefix::media_with_dynamic_prefix())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_with_signed_downloads::media_with_signed_downloads())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().limits(document! { "fileSize": 1000000 }))
}
