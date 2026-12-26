use cargohold::{
    CloudCollection, Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig, document,
    sharp_transformer,
    storage::{ClientUpload, ClientUploads},
};

use crate::apps::{
    helpers::shared::storage_emulators::s3_storage,
    storage_s3::{
        client_uploads::collections::{
            media_container, media_header_only, media_header_only_with_sizes,
        },
        collections::{media, media_with_prefix, users},
    },
};

pub fn config(config: Config) -> Config {
    let access = |upload: ClientUpload| !upload.req.headers.contains_key("x-disallow-access");
    let storage = s3_storage()
        .client_uploads(ClientUploads::new().access(access))
        .collection("media-header-only", true)
        .collection("media-header-only-with-sizes", true)
        .collection("media", true)
        .collection(
            "media-with-prefix",
            CloudCollection::new().prefix("test-prefix"),
        );
    let thumbnail = ImageSize::new("thumbnail").height(300).width(400);
    let sharp = sharp_transformer().collection(
        "media-header-only-with-sizes",
        SharpCollection::new().variants([thumbnail]),
    );
    config
        .collection(media::media())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_container::media_container())
        .collection(media_header_only::media_header_only())
        .collection(media_header_only_with_sizes::media_header_only_with_sizes())
        .collection(users::users())
        .storage([storage])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new()
                .limits(document! { "fileSize": 10485760 })
                .transformers([sharp]),
        )
}
