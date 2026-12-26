use cargohold::{
    Config, Endpoint, ImageSize, SharpCollection, TypescriptConfig, UploadConfig, document,
    sharp_transformer,
};

use crate::apps::plugin_cloud_storage::{
    collections::{
        media, media_with_composite_prefixes, media_with_custom_url, media_with_disabled_plugin,
        media_with_generate_file_url, media_with_overwrite, media_with_prefix,
        media_with_throwing_hook, referenced_cloud_media, restricted_media, test_metadata,
        unversioned_cloud_media, users, versioned_cloud_media, versioned_converted_cloud_media,
        versioned_public_cloud_media, versioned_public_variant_cloud_media, versioned_s3_media,
    },
    r2,
};

// Not ported yet: plugins (cloudStoragePlugin), plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:199
// Not ported yet: plugins (cloudStoragePlugin), plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:248
// Not ported yet: plugins (cloudStoragePlugin), plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:190
// Not ported yet: storage, plugin-cloud-storage/buildPluginCloudStorageIntConfig.ts:294
pub fn config(config: Config) -> Config {
    config
        .collection(media::media())
        .collection(media_with_composite_prefixes::media_with_composite_prefixes())
        .collection(media_with_custom_url::media_with_custom_url())
        .collection(media_with_disabled_plugin::media_with_disabled_plugin())
        .collection(media_with_generate_file_url::media_with_generate_file_url())
        .collection(media_with_overwrite::media_with_overwrite())
        .collection(media_with_prefix::media_with_prefix())
        .collection(media_with_throwing_hook::media_with_throwing_hook())
        .collection(referenced_cloud_media::referenced_cloud_media())
        .collection(restricted_media::restricted_media())
        .collection(test_metadata::test_metadata())
        .collection(unversioned_cloud_media::unversioned_cloud_media())
        .collection(users::users())
        .collection(versioned_cloud_media::versioned_cloud_media())
        .collection(versioned_converted_cloud_media::versioned_converted_cloud_media())
        .collection(versioned_public_cloud_media::versioned_public_cloud_media())
        .collection(versioned_public_variant_cloud_media::versioned_public_variant_cloud_media())
        .collection(versioned_s3_media::versioned_s3_media())
        .endpoint(Endpoint::post(
            "/storage-r2-multi-part-upload",
            r2::post_storage_r2_multi_part_upload_handler,
        ))
        .endpoint(Endpoint::post(
            "/storage-r2-multi-part-upload-custom",
            r2::post_storage_r2_multi_part_upload_handler,
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new()
                .use_temp_files(true)
                .transformers([sharp_transformer()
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
                        "media-with-overwrite",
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
                        "test-metadata",
                        SharpCollection::new()
                            .format_options(document! { "format": "webp" })
                            .variants([ImageSize::new("thumbnail").width(300)]),
                    )
                    .collection(
                        "versioned-converted-cloud-media",
                        SharpCollection::new().format_options(document! { "format": "jpeg" }),
                    )
                    .collection(
                        "versioned-public-variant-cloud-media",
                        SharpCollection::new().variants([ImageSize::new("small").width(100)]),
                    )
                    .collection(
                        "versioned-s3-media",
                        SharpCollection::new().variants([ImageSize::new("small").width(100)]),
                    )]),
        )
}
