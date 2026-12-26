use cargohold::{
    Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig, document, sharp_transformer,
};

use crate::apps::storage_r2::collections::{
    media, media_client, media_container, media_with_prefix, users,
};

// Not ported yet: storage, storage-r2/config.ts:48
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_client::media_client())
        .collection(media_container::media_container())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new().transformers([sharp_transformer()
                .collection(
                    "media-client",
                    SharpCollection::new()
                        .resize_options(
                            document! { "height": 200, "position": "center", "width": 200 },
                        )
                        .variants([
                            ImageSize::new("square")
                                .crop("center")
                                .height(400)
                                .width(400),
                            ImageSize::new("sixteenByNineMedium")
                                .crop("center")
                                .height(450)
                                .width(900),
                        ]),
                )
                .collection(
                    "media",
                    SharpCollection::new()
                        .resize_options(
                            document! { "height": 200, "position": "center", "width": 200 },
                        )
                        .variants([
                            ImageSize::new("square")
                                .crop("center")
                                .height(400)
                                .width(400),
                            ImageSize::new("sixteenByNineMedium")
                                .crop("center")
                                .height(450)
                                .width(900),
                        ]),
                )]),
        )
}
