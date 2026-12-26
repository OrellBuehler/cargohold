use cargohold::{
    CanTransformArgs, Collection, Config, DefaultValue, Error, File, ImageSize, Result,
    SharpCollection, SharpDynamic, TransformFileArgs, TransformedFile, TypescriptConfig, Upload,
    UploadConfig, UploadTransformer, Value, file_at,
    js::{Js, in_radix, random},
    sharp_transformer, text,
};

use crate::apps::{
    storage_azure::{
        client_uploads::{
            collections::{media_header_only, media_header_only_with_sizes},
            ranged_poster_transformer,
        },
        collections::{media, users},
    },
    upload_transformers::transformers::renamed,
};

fn media() -> Collection {
    Collection::new("media")
        .upload(
            Upload::new()
                .modify_response_headers(media::media_modify_response_headers)
                .disable_local_storage(true)
                .allow_restricted_file_types(true),
        )
        .field(text("alt").label("Alt Text"))
        .versions(false)
}

fn media_with_prefix() -> Collection {
    Collection::new("media-with-prefix")
        .upload(
            Upload::new()
                .disable_local_storage(false)
                .allow_restricted_file_types(true),
        )
        .versions(false)
}

fn media_with_doc_prefix() -> Collection {
    Collection::new("media-with-doc-prefix")
        .upload(
            Upload::new()
                .filename_compound_index(["prefix", "filename"])
                .allow_restricted_file_types(true),
        )
        .field(text("prefix").default_value(DefaultValue::function(|_| {
            Value::from(format!(
                "doc-{}",
                in_radix(random(), 36).slice(2, 10).to_text()
            ))
        })))
        .versions(false)
}

fn media_header_only() -> Collection {
    Collection::new("media-header-only")
        .before_validate(media_header_only::media_header_only_before_validate)
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .allow_restricted_file_types(true),
        )
        .versions(false)
}

fn media_header_only_with_sizes() -> Collection {
    Collection::new("media-header-only-with-sizes")
        .field(text("prefix"))
        .before_validate(media_header_only_with_sizes::media_header_only_with_sizes_before_validate)
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .allow_restricted_file_types(true),
        )
        .versions(false)
}

fn media_header_only_video() -> Collection {
    Collection::new("media-header-only-video")
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .allow_restricted_file_types(true),
        )
        .versions(false)
}

fn media_video_allow_list() -> Collection {
    Collection::new("media-video-allow-list")
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .mime_types(["video/*"])
                .allow_restricted_file_types(true),
        )
        .versions(false)
}

fn transform_file(_: TransformFileArgs) -> Result<TransformedFile> {
    Err(Error::internal("A declining transformer ran"))
}

async fn transform_file_2(args: TransformFileArgs) -> Result<TransformedFile> {
    let data = args.source.read(None).await?;
    let data = String::from_utf8_lossy(&data).to_uppercase();
    let file = File {
        name: args.source.filename.clone(),
        mimetype: args.source.mime_type.clone(),
        size: data.len() as u64,
        data: data.into(),
        ..File::default()
    };
    Ok(complete(file))
}

async fn transform_file_3(args: TransformFileArgs) -> Result<TransformedFile> {
    let file = file_at("../../uploads/small.png").await?;
    Ok(complete(renamed(&args.source.filename, file)))
}

fn complete(file: File) -> TransformedFile {
    TransformedFile {
        file: Some(file),
        is_complete: true,
        transforms: None,
    }
}

// Not ported yet: storage, storage-azure/client-uploads/config.ts:64
pub fn config(config: Config) -> Config {
    config
        .collection(media())
        .collection(media_with_prefix())
        .collection(media_with_doc_prefix())
        .collection(media_header_only())
        .collection(media_header_only_with_sizes())
        .collection(media_header_only_video())
        .collection(media_video_allow_list())
        .collection(users::users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(
            UploadConfig::new().transformers([
                sharp_transformer()
                    .dynamic(SharpDynamic {
                        collections: Some(vec!["media-with-doc-prefix".into()]),
                        ..SharpDynamic::default()
                    })
                    .collection(
                        "media-header-only-with-sizes",
                        SharpCollection::new()
                            .variants([ImageSize::new("thumbnail").height(300).width(400)]),
                    )
                    .into(),
                UploadTransformer::new("declining")
                    .can_transform(|_| false)
                    .mime_types(["audio/*"])
                    .transform_file(transform_file),
                UploadTransformer::new("uppercase-text")
                    .mime_types(["text/plain"])
                    .transform_file(transform_file_2),
                UploadTransformer::new("replace-png")
                    .can_transform(|args: CanTransformArgs| {
                        args.collection_slug == "media-header-only"
                    })
                    .mime_types(["image/png"])
                    .transform_file(transform_file_3),
                UploadTransformer::new("ranged-poster")
                    .mime_types(["video/mp4"])
                    .init(ranged_poster_transformer::init)
                    .transform_variant(ranged_poster_transformer::transform_variant),
            ]),
        )
}
