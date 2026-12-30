use http::HeaderMap;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{
    Document, FileStorage, Function, Req, Response, SyncFunction, Toggle, UploadInstructions,
    Value, macros::model, toggle::toggles,
};

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Upload {
        adapter: Option<String>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        admin: Document,
        admin_thumbnail: Option<AdminThumbnail>,
        allow_restricted_file_types: bool,
        bulk_upload: bool = true,
        cache_tags: bool = true,
        crop: Option<bool>,
        disable_local_storage: bool,
        display_preview: Option<bool>,
        external_file_header_filter: fn(ExternalHeadersArgs) -> HeaderMap,
        #[serde(skip)]
        file_store: Option<FileStorage>,
        filename_compound_index: Vec<String>,
        files_required_on_create: Option<bool>,
        focal_point: Option<bool>,
        handlers: Vec<Function<UploadHandlerArgs, Option<Response>>>,
        has_image_adjustments: Option<bool>,
        hide_file_input_on_create: bool,
        hide_remove_file: bool,
        mime_types: Vec<String>,
        modify_response_headers: fn(HeaderMap) -> HeaderMap,
        #[serde(rename = "pasteURL")]
        paste_url: Toggle<PasteUrl>,
        #[serde(skip)]
        remove_metadata: bool,
        skip_safe_fetch: Option<SkipSafeFetch>,
        static_dir: Option<String>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        transfer: Document,
        #[serde(skip)]
        upload_instructions: Option<UploadInstructions>,
        variant_owners: Vec<VariantOwner>,
        variants: Vec<ImageSize>,
    }
}

#[derive(Clone, Debug)]
pub struct ExternalHeadersArgs {
    pub headers: HeaderMap,
    pub is_same_origin: bool,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SkipSafeFetch {
    Always(bool),
    For(Vec<AllowedUrl>),
}

impl From<bool> for SkipSafeFetch {
    fn from(skips: bool) -> Self {
        Self::Always(skips)
    }
}

impl From<Vec<AllowedUrl>> for SkipSafeFetch {
    fn from(urls: Vec<AllowedUrl>) -> Self {
        Self::For(urls)
    }
}

#[derive(Clone, Debug)]
pub struct UploadHandlerArgs {
    pub req: Req,
    pub doc: Option<Document>,
    pub collection: String,
    pub filename: String,
    pub prefix: Option<String>,
    pub is_original: bool,
    pub transform: bool,
    pub upload_reference: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AdminThumbnail {
    Variant(String),
    Function(SyncFunction<Document, Option<String>>),
}

impl From<&str> for AdminThumbnail {
    fn from(variant: &str) -> Self {
        Self::Variant(variant.into())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PasteUrl {
    pub allow_list: Vec<AllowedUrl>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AllowedUrl {
    pub hostname: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pathname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VariantOwner {
    pub mime_types: Vec<String>,
    pub slug: String,
    pub variant_names: Vec<String>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub variant_transform_keys: IndexMap<String, Vec<String>>,
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct ImageSize(name: String) {
        #[serde(skip_serializing_if = "Document::is_empty")]
        admin: Document,
        crop: Option<String>,
        format_options: Option<Document>,
        generate_image_name: fn(ImageNameArgs) -> String,
        height: Option<i64>,
        position: Option<String>,
        trim_options: Option<Value>,
        uses_transform_keys: Option<Vec<String>>,
        width: Option<i64>,
        without_enlargement: Option<bool>,
        #[serde(flatten)]
        other: Document,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageNameArgs {
    pub extension: String,
    pub height: u32,
    pub original_name: String,
    pub size_name: String,
    pub width: u32,
}

toggles!(PasteUrl, Upload);
