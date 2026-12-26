use cargohold::{
    CloudCollection, Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig, document,
    sharp_transformer,
    storage::s3::{Download, S3Collection, SignedDownloads},
};

use crate::apps::{
    helpers::shared::{
        prove_source_hash_transformer::prove_source_hash_transformer,
        storage_emulators::s3_storage, storage_media_sharp_options::storage_media_sharp_options,
    },
    storage_s3::collections::{
        media, media_with_always_insert_fields, media_with_direct_access,
        media_with_dynamic_prefix, media_with_prefix, media_with_signed_downloads, users,
    },
};

pub fn config(config: Config) -> Config {
    let downloads = SignedDownloads::new().should_use_signed_url(|download: Download| {
        let header = download.req.headers.get("x-disable-signed-url");
        header.is_none_or(|value| value != "true")
    });
    let storage = s3_storage()
        .collection("media", true)
        .collection(
            "media-with-direct-access",
            CloudCollection::new().disable_payload_access_control(true),
        )
        .collection("media-with-dynamic-prefix", true)
        .collection(
            "media-with-prefix",
            CloudCollection::new().prefix("test-prefix"),
        )
        .collection(
            "media-with-signed-downloads",
            S3Collection::default().signed_downloads(downloads),
        );
    let disabled = s3_storage()
        .collection("media-with-always-insert-fields", CloudCollection::new())
        .enabled(false);
    let thumbnail = ImageSize::new("thumbnail")
        .crop("center")
        .height(300)
        .width(400);
    let sharp = sharp_transformer()
        .collection("media", storage_media_sharp_options())
        .collection(
            "media-with-direct-access",
            SharpCollection::new().variants([thumbnail]),
        );
    config
        .collection(media::media())
        .collection(media_with_always_insert_fields::media_with_always_insert_fields())
        .collection(media_with_direct_access::media_with_direct_access())
        .collection(media_with_dynamic_prefix::media_with_dynamic_prefix())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_with_signed_downloads::media_with_signed_downloads())
        .collection(users::users())
        .storage([storage, disabled])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new()
                .limits(document! { "fileSize": 1000000 })
                .transformers([prove_source_hash_transformer(), sharp.into()]),
        )
}
