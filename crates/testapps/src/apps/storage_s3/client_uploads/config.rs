use cargohold::{Config, TypescriptConfig, UploadConfig, document};

use crate::apps::storage_s3::{
    client_uploads::collections::{
        media_container, media_header_only, media_header_only_with_sizes,
    },
    collections::{media, media_with_prefix, users},
};

// Not ported yet: storage, storage-s3/client-uploads/config.ts:45
// Not ported yet: upload.transformers, storage-s3/client-uploads/config.ts:77
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_container::media_container())
        .collection(media_header_only::media_header_only())
        .collection(media_header_only_with_sizes::media_header_only_with_sizes())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().limits(document! { "fileSize": 10485760 }))
}
