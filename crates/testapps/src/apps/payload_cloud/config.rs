use std::env;

use cargohold::{
    Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig, sharp_transformer,
};

use crate::apps::payload_cloud::collections::{documents, media, users};

// Not ported yet: plugins (payloadCloudPlugin), payload-cloud/config.ts:30
pub fn config(config: Config) -> Config {
    config
        .collection(documents::documents())
        .collection(media::media())
        .collection(users::users())
        .server_url(env::var("PAYLOAD_PUBLIC_SERVER_URL").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new()
                .transformers([sharp_transformer().collection(
                    "media",
                    SharpCollection::new().variants([
                        ImageSize::new("square")
                            .crop("center")
                            .height(400)
                            .width(400),
                        ImageSize::new("sixteenByNineMedium")
                            .crop("center")
                            .height(450)
                            .width(900),
                    ]),
                )])
                .use_temp_files(true),
        )
}
