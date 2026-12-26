use cargohold::{
    CloudCollection, Config, TypescriptConfig,
    storage::{ClientUpload, ClientUploads},
};

use crate::apps::{
    helpers::shared::storage_emulators::vercel_blob_storage,
    storage_vercel_blob::{collections::users, upload_sessions::collections::videos},
};

pub fn config(config: Config) -> Config {
    let access = |upload: ClientUpload| !upload.req.headers.contains_key("x-disallow-access");
    let storage = vercel_blob_storage()
        .client_uploads(ClientUploads::new().access(access))
        .collection(
            "videos",
            CloudCollection::new().prefix("upload-sessions-test"),
        );
    config
        .collection(videos::videos())
        .collection(users::users())
        .storage([storage])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
