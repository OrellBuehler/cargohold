mod fields;
mod folder;
mod hooks;
mod object;
mod plugin;
mod store;

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use cargohold_contracts::{
    Collection, Document, Field, FileContent, Function, ImageSize, IntoFunction, Req, Response,
    Result, UploadHandlerArgs, UploadInstructions, Value,
};

use crate::names::encode;

pub use folder::{CloudFolder, Reserved};
pub use object::{ObjectSource, StoredObject, header_value, serve_object};
pub use plugin::CloudStorage;

#[derive(Clone, Debug)]
pub struct CloudUpload {
    pub collection: String,
    pub content: FileContent,
    pub doc: Document,
    pub filename: String,
    pub key: String,
    pub mime_type: String,
    pub req: Req,
}

impl CloudUpload {
    pub async fn bytes(&self) -> Result<Bytes> {
        Ok(match &self.content {
            FileContent::Bytes(bytes) => bytes.clone(),
            FileContent::Path(path) => tokio::fs::read(path).await?.into(),
        })
    }
}

#[derive(Clone, Debug)]
pub struct CloudFile {
    pub collection: String,
    pub doc: Arc<Document>,
    pub filename: String,
    pub key: String,
    pub prefix: String,
    pub variant: Option<ImageSize>,
}

impl CloudFile {
    pub fn path(&self) -> String {
        let folder = self.key.strip_suffix(&self.filename).unwrap_or_default();
        format!("{folder}{}", encode(&self.filename))
    }
}

#[derive(Clone, Debug)]
pub struct AdminHandler {
    pub path: String,
    pub props: Document,
}

#[async_trait]
pub trait CloudAdapter: Send + Sync {
    fn name(&self) -> &str;

    async fn upload(&self, upload: CloudUpload) -> Result<Document>;
    async fn copy(&self, req: &Req, from: &str, to: &str) -> Result<()>;
    async fn delete(&self, req: &Req, key: &str) -> Result<()>;
    async fn serve(&self, folder: &CloudFolder, args: UploadHandlerArgs) -> Result<Response>;

    async fn init(&self) -> Result<()> {
        Ok(())
    }

    fn fields(&self) -> Vec<Field> {
        Vec::new()
    }

    fn url(&self, _file: &CloudFile) -> Option<String> {
        None
    }

    fn admin_handler(&self) -> Option<AdminHandler> {
        None
    }

    fn upload_instructions(
        &self,
        _collection: &Collection,
        _folder: &CloudFolder,
    ) -> Option<UploadInstructions> {
        None
    }
}

#[derive(Clone, Default)]
pub struct CloudCollection {
    pub adapter: Option<Arc<dyn CloudAdapter>>,
    pub disable_local_storage: Option<bool>,
    pub disable_payload_access_control: bool,
    pub file_url: Option<Function<CloudFile, Option<String>>>,
    pub prefix: String,
}

impl From<bool> for CloudCollection {
    fn from(_: bool) -> Self {
        Self::default()
    }
}

impl CloudCollection {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn adapter(mut self, adapter: impl CloudAdapter + 'static) -> Self {
        self.adapter = Some(Arc::new(adapter));
        self
    }

    pub fn disable_local_storage(mut self, disable: bool) -> Self {
        self.disable_local_storage = Some(disable);
        self
    }

    pub fn disable_payload_access_control(mut self, disable: bool) -> Self {
        self.disable_payload_access_control = disable;
        self
    }

    pub fn file_url<M>(mut self, url: impl IntoFunction<CloudFile, Option<String>, M>) -> Self {
        self.file_url = Some(url.into_function());
        self
    }

    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }
}

#[derive(Clone)]
struct Location {
    adapter: Arc<dyn CloudAdapter>,
    collection: String,
    file_url: Option<Function<CloudFile, Option<String>>>,
    folder: CloudFolder,
    is_public: bool,
}

impl Location {
    async fn url(
        &self,
        doc: &Arc<Document>,
        filename: &str,
        prefix: String,
        variant: Option<ImageSize>,
    ) -> Result<Option<Value>> {
        let file = CloudFile {
            collection: self.collection.clone(),
            doc: doc.clone(),
            filename: filename.into(),
            key: self.folder.key(&prefix, filename)?,
            prefix,
            variant,
        };
        match &self.file_url {
            Some(url) => Ok(Some(url.call(file).await?.into())),
            None if self.is_public => Ok(self.adapter.url(&file).map(Into::into)),
            None => Ok(None),
        }
    }
}
