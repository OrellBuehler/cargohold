use cargohold::{Config, TypescriptConfig, UploadConfig};

use crate::apps::upload_transformers::{
    collections::{
        contract_media, converted_variant_media, hook_variant_media, image_hook_media,
        no_local_storage_hook_variant_media, outside_fit_media, request_variants_media,
        resize_preview_media, several_owners_media, transformer_media,
        unstored_request_variants_media, variant_media, versioned_hook_variant_media,
    },
    transformers::transformers,
};

pub fn config(config: Config) -> Config {
    config
        .collection(transformer_media::transformer_media())
        .collection(resize_preview_media::resize_preview_media())
        .collection(outside_fit_media::outside_fit_media())
        .collection(variant_media::variant_media())
        .collection(converted_variant_media::converted_variant_media())
        .collection(request_variants_media::request_variants_media())
        .collection(unstored_request_variants_media::unstored_request_variants_media())
        .collection(several_owners_media::several_owners_media())
        .collection(contract_media::contract_media())
        .collection(hook_variant_media::hook_variant_media())
        .collection(image_hook_media::image_hook_media())
        .collection(versioned_hook_variant_media::versioned_hook_variant_media())
        .collection(no_local_storage_hook_variant_media::no_local_storage_hook_variant_media())
        .upload(UploadConfig::new().transformers(transformers()))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
