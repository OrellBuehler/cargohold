use std::time::{SystemTime, UNIX_EPOCH};

use cargohold::{Collection, Config, TypescriptConfig, Upload, storage::azure::ContainerAccess};

use crate::apps::{
    helpers::shared::storage_emulators::azure_storage_in, storage_azure::collections::users,
};

fn private_media() -> Collection {
    Collection::new("private-media").upload(Upload::new().disable_local_storage(true))
}

fn public_media() -> Collection {
    Collection::new("public-media").upload(Upload::new().disable_local_storage(true))
}

pub fn config(config: Config) -> Config {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let run = now.unwrap_or_default().as_millis();
    let private =
        azure_storage_in(format!("azure-private-default-{run}")).collection("private-media", true);
    let public = azure_storage_in(format!("azure-public-optin-{run}"))
        .collection("public-media", true)
        .container_access(ContainerAccess::Blob);
    config
        .collection(private_media())
        .collection(public_media())
        .collection(users::users())
        .storage([private, public])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
