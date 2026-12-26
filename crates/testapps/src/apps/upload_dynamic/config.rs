use cargohold::{CloudStorage, Config, Localization, TypescriptConfig, UploadConfig};

use crate::apps::{
    plugin_cloud_storage::cloud,
    upload_dynamic::{
        collections::{
            dynamic_media, public_cloud_media, restricted_dynamic_media, versioned_cloud_media,
            versioned_dynamic_media,
        },
        transformers::transformers,
    },
};

pub fn config(config: Config) -> Config {
    let cloud = CloudStorage::new()
        .collection("public-cloud-dynamic-media", cloud::public())
        .collection("versioned-cloud-dynamic-media", cloud::public());
    config
        .plugin(cloud.plugin())
        .collection(dynamic_media::dynamic_media())
        .collection(public_cloud_media::public_cloud_media())
        .collection(restricted_dynamic_media::restricted_dynamic_media())
        .collection(versioned_dynamic_media::versioned_dynamic_media())
        .collection(versioned_cloud_media::versioned_cloud_media())
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
        .upload(UploadConfig::new().transformers(transformers()))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
