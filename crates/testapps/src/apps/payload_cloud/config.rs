use cargohold::{Config, TypescriptConfig, UploadConfig};

use crate::apps::payload_cloud::collections::{documents, media, users};

// Not ported yet: plugins (payloadCloudPlugin), payload-cloud/config.ts:30
// Not ported yet: upload.transformers, payload-cloud/config.ts:36
pub fn config(config: Config) -> Config {
    config
        .collection(documents::documents())
        .collection(media::media())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().use_temp_files(true))
}
