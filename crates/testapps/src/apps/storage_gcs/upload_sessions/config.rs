use cargohold::{
    Config, TypescriptConfig,
    storage::{ClientUpload, ClientUploads},
};

use crate::apps::{
    helpers::shared::storage_emulators::signing_gcs_storage,
    storage_gcs::{
        collections::users,
        upload_sessions::collections::{videos, videos_missing_bucket, videos_small_segments},
    },
};

pub fn config(config: Config) -> Config {
    let access = |upload: ClientUpload| !upload.req.headers.contains_key("x-disallow-access");
    let storage = signing_gcs_storage("gcs-upload-sessions")
        .client_uploads(ClientUploads::new().access(access))
        .collection("videos", true)
        .collection("videos-small-segments", true);
    let missing = signing_gcs_storage("gcs-upload-sessions-missing")
        .client_uploads(true)
        .collection("videos-missing-bucket", true);
    config
        .collection(videos::videos())
        .collection(videos_small_segments::videos_small_segments())
        .collection(videos_missing_bucket::videos_missing_bucket())
        .collection(users::users())
        .storage([storage, missing])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
