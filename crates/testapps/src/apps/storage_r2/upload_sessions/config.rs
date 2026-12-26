use cargohold::{
    Config, TypescriptConfig,
    storage::{ClientUpload, ClientUploads},
};

use crate::apps::{
    helpers::shared::storage_emulators::r2_storage,
    storage_r2::{collections::users, upload_sessions::collections::videos},
};

pub fn config(config: Config) -> Config {
    let access = |upload: ClientUpload| !upload.req.headers.contains_key("x-disallow-access");
    let storage = r2_storage()
        .client_uploads(ClientUploads::new().access(access))
        .collection("videos", true);
    config
        .collection(videos::videos())
        .collection(users::users())
        .storage([storage])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
