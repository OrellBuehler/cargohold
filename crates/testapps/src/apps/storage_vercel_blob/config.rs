use cargohold::{
    CloudCollection, Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig,
    sharp_transformer,
};

use crate::apps::{
    helpers::shared::{
        prove_source_hash_transformer::prove_source_hash_transformer,
        storage_emulators::vercel_blob_storage,
        storage_media_sharp_options::storage_media_sharp_options,
    },
    storage_vercel_blob::collections::{
        media, media_with_always_insert_fields, media_with_direct_access,
        media_with_dynamic_prefix, media_with_prefix, users,
    },
};

pub fn config(config: Config) -> Config {
    let direct = CloudCollection::new().disable_payload_access_control(true);
    let in_folder = |prefix: &str| CloudCollection::new().prefix(prefix);
    let storage = vercel_blob_storage()
        .collection("media", true)
        .collection("media-with-direct-access", direct)
        .collection("media-with-dynamic-prefix", true)
        .collection("media-with-prefix", in_folder("test-prefix"));
    let disabled = vercel_blob_storage()
        .collection("media-with-always-insert-fields", in_folder(""))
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
        .collection(users::users())
        .storage([storage, disabled])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([prove_source_hash_transformer(), sharp.into()]))
}
