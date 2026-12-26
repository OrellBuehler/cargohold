use cargohold::{
    Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig, document, sharp_transformer,
};

use crate::apps::storage_s3::{
    client_uploads::collections::{
        media_container, media_header_only, media_header_only_with_sizes,
    },
    collections::{media, media_with_prefix, users},
};

// Not ported yet: storage, storage-s3/client-uploads/config.ts:45
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_container::media_container())
        .collection(media_header_only::media_header_only())
        .collection(media_header_only_with_sizes::media_header_only_with_sizes())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new()
                .limits(document! { "fileSize": 10485760 })
                .transformers([sharp_transformer().collection(
                    "media-header-only-with-sizes",
                    SharpCollection::new()
                        .variants([ImageSize::new("thumbnail").height(300).width(400)]),
                )]),
        )
}
