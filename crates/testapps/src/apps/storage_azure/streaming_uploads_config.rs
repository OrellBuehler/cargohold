use cargohold::{CloudCollection, Config, TypescriptConfig, UploadConfig};

use crate::apps::{
    helpers::shared::storage_emulators::azure_storage,
    storage_azure::collections::{media, media_with_prefix, users},
};

pub fn config(config: Config) -> Config {
    let storage = azure_storage().collection("media", true).collection(
        "media-with-prefix",
        CloudCollection::new().prefix("test-prefix"),
    );
    config
        .collection(media::media())
        .collection(media_with_prefix::media_with_prefix())
        .collection(users::users())
        .storage([storage])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().use_temp_files(true))
}
