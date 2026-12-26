use cargohold::{
    CloudCollection, Collection, Config, DefaultValue, TypescriptConfig, Upload, UploadConfig,
    Value,
    js::{Js, in_radix, random},
    text,
};

use crate::apps::{
    helpers::shared::storage_emulators::azure_storage,
    storage_azure::{
        client_uploads::{
            collections::{media_header_only, media_header_only_with_sizes},
            transformers::transformers,
        },
        collections::{media, users},
    },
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

pub fn config(config: Config) -> Config {
    let in_folder = |prefix: &str| CloudCollection::new().prefix(prefix);
    let storage = azure_storage()
        .client_uploads(true)
        .collection("media-header-only", true)
        .collection("media-header-only-video", true)
        .collection("media-header-only-with-sizes", true)
        .collection("media-video-allow-list", true)
        .collection("media", true)
        .collection("media-with-doc-prefix", in_folder("docprefix-collection"))
        .collection("media-with-prefix", in_folder("test-prefix"));
    config
        .collection(media())
        .collection(media_with_prefix())
        .collection(media_with_doc_prefix())
        .collection(media_header_only())
        .collection(media_header_only_with_sizes())
        .collection(media_header_only_video())
        .collection(media_video_allow_list())
        .collection(users::users())
        .storage([storage])
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .upload(UploadConfig::new().transformers(transformers()))
}
