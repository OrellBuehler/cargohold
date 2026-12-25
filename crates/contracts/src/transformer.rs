use std::{
    any::Any,
    fmt,
    sync::{Arc, Mutex, PoisonError},
};

use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::{
    Body, ByteRange, ByteStream, Config, Document, File, Function, Req, Response, Result, Validity,
    Value, function::outputs, macros::model,
};

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct UploadTransformer(slug: String) {
        can_transform: async fn(CanTransformArgs) -> TransformPlan,
        handle_request: async fn(TransformRequestArgs) -> TransformedRequest,
        #[serde(skip_deserializing)]
        init: async fn(Config) -> Config,
        #[serde(skip)]
        marker: Option<Marker>,
        mime_types: Vec<String>,
        transform_definitions: Vec<TransformDefinition>,
        transform_file: async fn(TransformFileArgs) -> TransformedFile,
        transform_variant: async fn(TransformVariantArgs) -> Option<TransformedVariant>,
    }
}

#[derive(Clone)]
pub struct Marker(Arc<dyn Any + Send + Sync>);

impl Marker {
    pub fn new(value: impl Any + Send + Sync) -> Self {
        Self(Arc::new(value))
    }

    pub fn get<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }

    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for Marker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Marker")
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct TransformDefinition(key: String, schema: Value) {
        validate: async fn(TransformValidateArgs) -> Validity,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformOperation {
    Request,
    Upload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformPurpose {
    PersistedDefault,
    RequestOverride,
}

#[derive(Clone, Debug)]
pub struct CanTransformArgs {
    pub req: Req,
    pub collection_slug: String,
    pub doc: Arc<Document>,
    pub document_id: Option<Value>,
    pub mime_type: String,
    pub operation: TransformOperation,
    pub original_doc: Arc<Document>,
    pub purpose: Option<TransformPurpose>,
    pub variant_name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransformPlan {
    pub can_transform: bool,
    pub handled_transform_keys: Vec<String>,
    pub options: Option<Value>,
}

impl From<bool> for TransformPlan {
    fn from(can_transform: bool) -> Self {
        Self {
            can_transform,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug)]
pub struct TransformFileArgs {
    pub req: Req,
    pub collection_slug: String,
    pub doc: Arc<Document>,
    pub options: Option<Value>,
    pub original_doc: Arc<Document>,
    pub original_source: FileSource,
    pub source: FileSource,
    pub variant_name: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct TransformedFile {
    pub file: Option<File>,
    pub is_complete: bool,
    pub transforms: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct TransformVariantArgs {
    pub req: Req,
    pub collection_slug: String,
    pub doc: Arc<Document>,
    pub options: Option<Value>,
    pub original_source: FileSource,
    pub source: FileSource,
    pub variant_name: String,
}

#[derive(Clone, Debug)]
pub struct TransformedVariant {
    pub file: File,
    pub height: Option<u32>,
    pub width: Option<u32>,
}

impl From<File> for TransformedVariant {
    fn from(file: File) -> Self {
        Self {
            file,
            height: None,
            width: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TransformRequestArgs {
    pub req: Req,
    pub collection_slug: String,
    pub doc: Arc<Document>,
    pub document_id: Value,
    pub filename: String,
    pub mime_type: String,
    pub options: Option<Value>,
    pub original_doc: Arc<Document>,
    pub original_file: Function<(), Response>,
    pub source_file: Function<(), Response>,
    pub variant_name: Option<String>,
}

#[derive(Debug, Default)]
pub struct TransformedRequest {
    pub is_complete: bool,
    pub response: Option<Response>,
}

#[derive(Clone, Debug)]
pub struct TransformValidateArgs {
    pub req: Req,
    pub collection_slug: String,
    pub doc: Arc<Document>,
    pub original_doc: Arc<Document>,
    pub transforms: Arc<Document>,
    pub value: Value,
}

#[derive(Clone)]
pub struct FileSource {
    pub filename: String,
    pub mime_type: String,
    pub size: u64,
    open: Function<Option<ByteRange>, ByteStream>,
    parsed: Arc<Mutex<Option<Arc<dyn Any + Send + Sync>>>>,
}

impl FileSource {
    pub fn new(
        filename: impl Into<String>,
        mime_type: impl Into<String>,
        size: u64,
        open: Function<Option<ByteRange>, ByteStream>,
    ) -> Self {
        Self {
            filename: filename.into(),
            mime_type: mime_type.into(),
            size,
            open,
            parsed: Arc::default(),
        }
    }

    pub async fn stream(&self, range: Option<ByteRange>) -> Result<ByteStream> {
        self.open.call(range).await
    }

    pub async fn read(&self, range: Option<ByteRange>) -> Result<Bytes> {
        Body::Stream(self.stream(range).await?)
            .collect(usize::MAX)
            .await
    }

    pub fn parsed<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        let parsed = self.parsed.lock().unwrap_or_else(PoisonError::into_inner);
        parsed.clone()?.downcast().ok()
    }

    pub fn keep_parsed(&self, parsed: Arc<dyn Any + Send + Sync>) {
        *self.parsed.lock().unwrap_or_else(PoisonError::into_inner) = Some(parsed);
    }
}

impl fmt::Debug for FileSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileSource")
            .field("filename", &self.filename)
            .field("mime_type", &self.mime_type)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

outputs! {
    ByteStream => ByteStream: |stream| stream;
    TransformPlan => TransformPlan: |plan| plan;
    TransformedFile => TransformedFile: |file| file;
    TransformedRequest => TransformedRequest: |request| request;
    () => Option<TransformedVariant>: |()| None;
    TransformedVariant => Option<TransformedVariant>: |variant| Some(variant);
    Option<TransformedVariant> => Option<TransformedVariant>: |variant| variant;
    bool => TransformPlan: |can_transform| can_transform.into();
}
