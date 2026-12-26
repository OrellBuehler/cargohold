use cargohold::{CloudCollection, Config, TypescriptConfig, UploadConfig, sharp_transformer};

use crate::apps::{
    helpers::shared::{
        storage_emulators::r2_storage, storage_media_sharp_options::storage_media_sharp_options,
    },
    storage_r2::collections::{media, media_client, media_container, media_with_prefix, users},
};

pub fn config(config: Config) -> Config {
    let in_folder = CloudCollection::new().prefix("test-prefix");
    let storage = r2_storage()
        .collection("media-with-prefix", in_folder)
        .collection("media", true);
    let from_browser = r2_storage()
        .client_uploads(true)
        .collection("media-client", true);
    let sharp = sharp_transformer()
        .collection("media-client", storage_media_sharp_options())
        .collection("media", storage_media_sharp_options());
    config
        .collection(media::media())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_client::media_client())
        .collection(media_container::media_container())
        .collection(users::users())
        .storage([storage, from_browser])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers([sharp]))
}
