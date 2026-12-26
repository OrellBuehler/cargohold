use cargohold::{
    Config, Localization, SharpCollection, Storage, TypescriptConfig, UploadConfig, document,
    sharp_transformer,
    storage::{ClientUpload, ClientUploads, S3Storage},
};

use crate::apps::{
    helpers::shared::storage_emulators::{s3_config, s3_storage},
    storage_s3::{
        collections::users,
        upload_sessions::{
            collections::{images_transformed, videos, videos_missing_bucket, videos_with_drafts},
            fail_initiation::FailInitiation,
        },
    },
};

pub fn config(config: Config) -> Config {
    let access = |upload: ClientUpload| !upload.req.headers.contains_key("x-disallow-access");
    let storage = s3_storage()
        .client_uploads(ClientUploads::new().access(access))
        .collection("images-transformed", true)
        .collection("videos", true)
        .collection("videos-with-drafts", true);
    let missing = S3Storage::new("payload-upload-sessions-missing-bucket")
        .client_uploads(true)
        .collection("videos-missing-bucket", true)
        .config(s3_config());
    let storage: [Storage; 3] = [storage.into(), FailInitiation.into(), missing.into()];
    let sharp = sharp_transformer().collection(
        "images-transformed",
        SharpCollection::new().format_options(document! { "format": "webp" }),
    );
    config
        .collection(videos::videos())
        .collection(videos_with_drafts::videos_with_drafts())
        .collection(videos_missing_bucket::videos_missing_bucket())
        .collection(images_transformed::images_transformed())
        .collection(users::users())
        .localization(Localization::new(vec!["en".into(), "de".into()], "en"))
        .storage(storage)
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new()
                .sessions(document! { "maxActive": 3 })
                .transformers([sharp]),
        )
}
