use cargohold::{Collection, Config, TypescriptConfig, Upload};

use crate::apps::storage_azure::collections::users;

fn private_media() -> Collection {
    Collection::new("private-media").upload(Upload::new().disable_local_storage(true))
}

fn public_media() -> Collection {
    Collection::new("public-media").upload(Upload::new().disable_local_storage(true))
}

// Not ported yet: storage, storage-azure/publicAccess.config.ts:47
pub fn config(config: Config) -> Config {
    config
        .collection(private_media())
        .collection(public_media())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
