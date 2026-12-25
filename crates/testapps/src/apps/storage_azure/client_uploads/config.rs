use cargohold::{Collection, Config, DefaultValue, TypescriptConfig, Upload, text};
use http::HeaderMap;

use crate::apps::storage_azure::{
    client_uploads::collections::{
        media_header_only, media_header_only_with_sizes, media_with_doc_prefix,
    },
    collections::users,
};

// Not ported yet: modifyResponseHeaders of a package
//
// modifyResponseHeaders({headers}){headers.set("X-Universal-Truth","Set")}
pub fn media_modify_response_headers(args: HeaderMap) -> HeaderMap {
    args
}

fn media() -> Collection {
    Collection::new("media")
        .upload(
            Upload::new()
                .modify_response_headers(media_modify_response_headers)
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
        .field(text("prefix").default_value(DefaultValue::function(
            media_with_doc_prefix::prefix_default_value,
        )))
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

// Not ported yet: storage, storage-azure/client-uploads/config.ts:64
// Not ported yet: upload.transformers, storage-azure/client-uploads/config.ts:92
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
}
