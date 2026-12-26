use cargohold::{
    Config, TypescriptConfig,
    storage::{ClientUpload, ClientUploads},
};

use crate::apps::{
    helpers::shared::storage_emulators::azure_storage_in,
    storage_azure::{
        collections::users,
        upload_sessions::collections::{videos, videos_missing_container},
    },
};

pub fn config(config: Config) -> Config {
    let access = |upload: ClientUpload| !upload.req.headers.contains_key("x-disallow-access");
    let storage = azure_storage_in("az-upload-sessions")
        .allow_container_create(true)
        .client_uploads(ClientUploads::new().access(access))
        .collection("videos", true);
    let missing = azure_storage_in("az-upload-sessions-missing")
        .allow_container_create(false)
        .client_uploads(true)
        .collection("videos-missing-container", true);
    config
        .collection(videos::videos())
        .collection(videos_missing_container::videos_missing_container())
        .collection(users::users())
        .storage([storage, missing])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
