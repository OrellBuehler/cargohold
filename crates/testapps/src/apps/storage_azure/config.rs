use cargohold::{CloudCollection, Config, TypescriptConfig, UploadConfig, sharp_transformer};

use crate::apps::{
    helpers::shared::{
        prove_source_hash_transformer::prove_source_hash_transformer,
        storage_emulators::azure_storage, storage_media_sharp_options::storage_media_sharp_options,
    },
    storage_azure::collections::{
        media, media_with_always_insert_fields, media_with_prefix, users,
    },
};

pub fn config(config: Config) -> Config {
    let in_folder = |prefix: &str| CloudCollection::new().prefix(prefix);
    let storage = azure_storage()
        .client_uploads(true)
        .collection("media", true)
        .collection("media-with-prefix", in_folder("test-prefix"));
    let disabled = azure_storage()
        .collection("media-with-always-insert-fields", in_folder(""))
        .enabled(false);
    let sharp = sharp_transformer().collection("media", storage_media_sharp_options());
    config
        .collection(media::media())
        .collection(media_with_always_insert_fields::media_with_always_insert_fields())
        .collection(media_with_prefix::media_with_prefix())
        .collection(users::users())
        .storage([storage, disabled])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([prove_source_hash_transformer(), sharp.into()]))
}
