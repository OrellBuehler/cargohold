use std::{any::Any, fmt, path::PathBuf, sync::Arc};

use async_trait::async_trait;
use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::{Config, Document, Error, Function, Req, Result, Value};

pub trait StorageAdapter: Any + Send + Sync {
    fn name(&self) -> &str;
    fn init(&self, config: Config) -> Result<Config>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRole {
    Default,
    Original,
    Variant(String),
}

#[derive(Clone, Debug)]
pub enum FileContent {
    Bytes(Bytes),
    Path(PathBuf),
}

#[derive(Clone, Debug)]
pub struct FileToSave {
    pub filename: String,
    pub role: Option<FileRole>,
    pub content: FileContent,
}

impl FileToSave {
    pub fn new(filename: impl Into<String>, data: impl Into<Bytes>) -> Self {
        Self {
            filename: filename.into(),
            role: None,
            content: FileContent::Bytes(data.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileLocation<'a> {
    pub object_key: Option<&'a str>,
    pub filename: &'a str,
    pub prefix: Option<&'a str>,
}

#[async_trait]
pub trait FileStore: Send + Sync {
    fn name(&self) -> &str;
    fn key(&self, location: FileLocation<'_>) -> Result<String>;

    async fn stage(
        &self,
        req: &Req,
        doc: &mut Document,
        files: Vec<FileToSave>,
        keys: &mut Vec<String>,
    ) -> Result<Document>;

    async fn copy(&self, req: &Req, from: &str, to: &str) -> Result<()>;
    async fn delete(&self, req: &Req, key: &str) -> Result<()>;

    async fn has_legacy_file(&self, _req: &Req, _doc: &Document) -> Result<bool> {
        Ok(false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UploadRequest {
    pub collection_slug: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc_prefix: Option<String>,
    pub filename: String,
    pub filesize: u64,
    pub mime_type: String,
}

#[derive(Clone, Debug)]
pub struct GenerateInstructions {
    pub req: Req,
    pub upload: UploadRequest,
    pub override_access: bool,
}

#[derive(Clone)]
pub struct UploadInstructions {
    pub generate: Function<GenerateInstructions, Value>,
    pub requires_receipt: bool,
    pub segments: Option<Arc<dyn SegmentedUploads>>,
    pub use_in_admin: bool,
}

impl fmt::Debug for UploadInstructions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UploadInstructions")
            .field("requires_receipt", &self.requires_receipt)
            .field("has_segments", &self.segments.is_some())
            .field("use_in_admin", &self.use_in_admin)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderOriginal {
    pub object_key: Option<String>,
    pub filename: String,
    pub key: String,
    pub prefix: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentLimits {
    pub is_ordered: bool,
    pub maximum_concurrency: u64,
    pub maximum_object_size: u64,
    pub maximum_segment_count: u64,
    pub maximum_segment_size: u64,
    pub minimum_segment_size: u64,
    pub recommended_segment_size: Option<u64>,
    pub segment_size_granularity: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub end: u64,
    pub number: u64,
    pub start: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSegment {
    pub number: u64,
    pub size: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SegmentRequest {
    #[serde(default, skip_serializing_if = "Document::is_empty")]
    pub headers: Document,
    pub method: String,
    pub number: u64,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReservedObject {
    #[serde(rename = "_objectKey")]
    pub object_key: String,
    pub filename: String,
    pub prefix: String,
    pub storage_file_path: String,
}

#[derive(Clone, Copy, Debug)]
pub struct SegmentedUpload<'a> {
    pub req: &'a Req,
    pub object: &'a ReservedObject,
    pub state: &'a Document,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CompletedUpload {
    Continues(Document),
    Stored { size: u64 },
}

#[async_trait]
pub trait SegmentedUploads: Send + Sync {
    fn limits(&self) -> SegmentLimits;

    async fn authorize(&self, _req: &Req, _collection: &str) -> Result<()> {
        Ok(())
    }

    async fn initiate(
        &self,
        req: &Req,
        upload: &UploadRequest,
    ) -> Result<(ReservedObject, Document)>;

    async fn segment_requests(
        &self,
        upload: SegmentedUpload<'_>,
        collection: &str,
        mime_type: &str,
        expires_in: u64,
        segments: &[Segment],
    ) -> Result<Vec<SegmentRequest>>;

    async fn stored_segments(&self, upload: SegmentedUpload<'_>) -> Result<Vec<StoredSegment>>;

    async fn complete(
        &self,
        upload: SegmentedUpload<'_>,
        segments: &[StoredSegment],
    ) -> Result<CompletedUpload>;

    async fn abort(&self, upload: SegmentedUpload<'_>) -> Result<()>;

    fn reports_size(&self) -> bool {
        false
    }

    async fn stored_size(&self, _upload: SegmentedUpload<'_>) -> Result<Option<u64>> {
        Err(Error::not_implemented("the size of a stored upload"))
    }

    fn cleans_segments(&self) -> bool {
        false
    }

    async fn clean_segments(&self, _upload: SegmentedUpload<'_>) -> Result<()> {
        Ok(())
    }
}
