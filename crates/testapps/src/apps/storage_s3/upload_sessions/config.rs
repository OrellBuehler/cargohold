use cargohold::{
    Config, Localization, SharpCollection, TypescriptConfig, UploadConfig, document,
    sharp_transformer,
};

use crate::apps::storage_s3::{
    collections::users,
    upload_sessions::collections::{
        images_transformed, videos, videos_missing_bucket, videos_with_drafts,
    },
};

// Not ported yet: storage, storage-s3/upload-sessions/config.ts:80
pub fn config(config: Config) -> Config {
    config
        .collection(videos::videos())
        .collection(videos_with_drafts::videos_with_drafts())
        .collection(videos_missing_bucket::videos_missing_bucket())
        .collection(images_transformed::images_transformed())
        .collection(users::users())
        .localization(Localization::new(vec!["en".into(), "de".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new()
                .sessions(document! { "maxActive": 3 })
                .transformers([sharp_transformer().collection(
                    "images-transformed",
                    SharpCollection::new().format_options(document! { "format": "webp" }),
                )]),
        )
}
