use cargohold::{
    CanTransformArgs, Config, ImageSize, SharpCollection, TypescriptConfig, UploadConfig,
    UploadTransformer, document, js::Query, sharp_transformer,
};

use crate::apps::{
    helpers::shared::prove_source_hash_transformer,
    storage_s3::collections::{
        media, media_with_always_insert_fields, media_with_direct_access,
        media_with_dynamic_prefix, media_with_prefix, media_with_signed_downloads, users,
    },
};

// Not ported yet: storage, storage-s3/config.ts:52
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_always_insert_fields::media_with_always_insert_fields())
        .collection(media_with_direct_access::media_with_direct_access())
        .collection(media_with_dynamic_prefix::media_with_dynamic_prefix())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_with_signed_downloads::media_with_signed_downloads())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new()
                .limits(document! { "fileSize": 1000000 })
                .transformers([
                    UploadTransformer::new("prove-source-hash")
                        .can_transform(|args: CanTransformArgs| {
                            args.req.uri.query_param("proveSourceHash").is_some()
                        })
                        .handle_request(prove_source_hash_transformer::handle_request)
                        .mime_types(["image/*"]),
                    sharp_transformer()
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
                        )
                        .collection(
                            "media-with-direct-access",
                            SharpCollection::new().variants([ImageSize::new("thumbnail")
                                .width(400)
                                .height(300)
                                .crop("center")]),
                        )
                        .into(),
                ]),
        )
}
