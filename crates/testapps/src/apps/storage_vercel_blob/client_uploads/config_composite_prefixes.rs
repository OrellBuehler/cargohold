use cargohold::{
    CloudCollection, Config, TypescriptConfig,
    storage::{ClientUpload, ClientUploads},
};

use crate::apps::{
    helpers::shared::storage_emulators::vercel_blob_storage,
    storage_vercel_blob::{
        client_uploads::collections::media_container,
        collections::{media, media_with_composite_prefixes, users},
    },
};

pub fn config(config: Config) -> Config {
    let access = |upload: ClientUpload| !upload.req.headers.contains_key("x-disallow-access");
    let storage = vercel_blob_storage()
        .client_uploads(ClientUploads::new().access(access))
        .collection("media", true)
        .collection(
            "media-with-composite-prefixes",
            CloudCollection::new().prefix("collection-prefix"),
        )
        .use_composite_prefixes(true);
    config
        .collection(media::media())
        .collection(media_container::media_container())
        .collection(media_with_composite_prefixes::media_with_composite_prefixes())
        .collection(users::users())
        .storage([storage])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
