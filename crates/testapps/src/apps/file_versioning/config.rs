use std::env;

use cargohold::{
    CanTransformArgs, Config, ImageSize, Localization, SharpCollection, SharpTransformer,
    TransformFileArgs, TransformPlan, TransformedFile, TypescriptConfig, UploadConfig,
    UploadTransformer, document,
    js::{Js, When},
    sharp_transformer,
};

use crate::apps::file_versioning::collections::{
    converted_media, draft_media, legacy_media, localized_media, media, plain_media,
    transformed_media, trash_media,
};

fn has_legacy_schema() -> bool {
    env::var("FILE_VERSIONING_LEGACY_SCHEMA").ok().is("true")
}

fn sharp() -> SharpTransformer {
    let small = ImageSize::new("small").height(200).width(200);
    sharp_transformer()
        .collection(
            "file-versioned-converted-media",
            SharpCollection::new().format_options(document! { "format": "jpeg" }),
        )
        .collection(
            "file-versioned-transformed-media",
            SharpCollection::new().variants([small]),
        )
}

fn flip_stage() -> UploadTransformer {
    UploadTransformer::new("flip-stage")
        .can_transform(|args: CanTransformArgs| {
            let slugs = [
                "file-versioned-transformed-media",
                "file-versioned-converted-media",
            ];
            TransformPlan {
                can_transform: slugs.contains(&args.collection_slug.as_str()),
                handled_transform_keys: vec!["flip".into()],
                options: None,
            }
        })
        .mime_types(["image/*"])
        .transform_file(|_: TransformFileArgs| TransformedFile::default())
}

pub fn config(config: Config) -> Config {
    config
        .when(has_legacy_schema(), |config| {
            config.collection(legacy_media::legacy_media())
        })
        .when(!has_legacy_schema(), |config| {
            config
                .collection(media::media())
                .collection(draft_media::draft_media())
                .collection(localized_media::localized_media())
                .collection(transformed_media::transformed_media())
                .collection(converted_media::converted_media())
                .collection(trash_media::trash_media())
                .collection(plain_media::plain_media())
        })
        .localization(Localization::new(vec!["en".into(), "de".into()], "en"))
        .upload(UploadConfig::new().when(!has_legacy_schema(), |upload| {
            upload.transformers([sharp().into(), flip_stage()])
        }))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
