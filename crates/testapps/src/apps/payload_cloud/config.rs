use cargohold::{Config, SharpCollection, TypescriptConfig, UploadConfig, sharp_transformer};

use crate::apps::helpers::shared::storage_media_sharp_options::storage_media_sharp_options;
use crate::apps::payload_cloud::collections::{documents, media, users};

// Not ported yet: plugins (payloadCloudPlugin), payload-cloud/config.ts:30
pub fn config(config: Config) -> Config {
    let media = SharpCollection::new().variants(storage_media_sharp_options().variants);
    let sharp = sharp_transformer().collection("media", media);
    config
        .collection(documents::documents())
        .collection(media::media())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new()
                .transformers([sharp])
                .use_temp_files(true),
        )
}
