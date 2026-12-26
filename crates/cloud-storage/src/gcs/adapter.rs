use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    Collection, Document, Function, GenerateInstructions, Req, Response, Result, UploadHandlerArgs,
    UploadInstructions, Value,
};
use cargohold_files::{CloudAdapter, CloudFile, CloudFolder, CloudUpload, serve_object};

use super::{Acl, bucket::Bucket, segments::GcsSegments};
use crate::{ClientUploads, access::http_instructions};

const ONLY_NEW: (&str, &str) = ("x-goog-if-generation-match", "0");
const UPLOAD_LIFETIME: u64 = 5 * 60 * 60;

#[derive(Clone)]
pub struct GcsAdapter {
    pub acl: Option<Acl>,
    pub bucket: Arc<Bucket>,
    pub client_uploads: ClientUploads,
}

impl GcsAdapter {
    async fn instructions(&self, folder: CloudFolder, args: GenerateInstructions) -> Result<Value> {
        let GenerateInstructions {
            req,
            upload,
            override_access,
        } = args;
        if !override_access {
            let collection = &upload.collection_slug;
            self.client_uploads.check(&req, collection).await?;
        }
        let reserved = folder.reserve(&req, &upload, None).await?;
        let headers = [ONLY_NEW, ("content-type", &upload.mime_type)];
        let url = self
            .bucket
            .presign(&reserved.key, &headers, UPLOAD_LIFETIME)
            .await?;
        Ok(http_instructions(&upload, &reserved, &url, ONLY_NEW))
    }
}

#[async_trait]
impl CloudAdapter for GcsAdapter {
    fn name(&self) -> &str {
        "gcs"
    }

    async fn upload(&self, file: CloudUpload) -> Result<Document> {
        let CloudUpload {
            content,
            key,
            mime_type,
            ..
        } = file;
        self.bucket.upload(&key, content, &mime_type).await?;
        if let Some(acl) = self.acl {
            self.bucket.set_acl(&key, acl).await?;
        }
        Ok(Document::new())
    }

    async fn copy(&self, _req: &Req, from: &str, to: &str) -> Result<()> {
        self.bucket.copy(from, to, self.acl).await
    }

    async fn delete(&self, _req: &Req, key: &str) -> Result<()> {
        self.bucket.delete(key, None).await
    }

    async fn serve(&self, folder: &CloudFolder, args: UploadHandlerArgs) -> Result<Response> {
        let key = folder.key_of(&args).await?;
        Ok(serve_object(&*self.bucket, &key, &args).await)
    }

    fn url(&self, file: &CloudFile) -> Option<String> {
        Some(self.bucket.public_url(&file.key))
    }

    fn upload_instructions(
        &self,
        _collection: &Collection,
        folder: &CloudFolder,
    ) -> Option<UploadInstructions> {
        if !self.client_uploads.is_enabled {
            return None;
        }
        let segments = GcsSegments {
            adapter: self.clone(),
            folder: folder.clone(),
        };
        let (adapter, folder) = (self.clone(), folder.clone());
        let generate = move |args: GenerateInstructions| {
            let (adapter, folder) = (adapter.clone(), folder.clone());
            async move { adapter.instructions(folder, args).await }
        };
        Some(UploadInstructions {
            generate: Function::new(generate),
            requires_receipt: true,
            segments: Some(Arc::new(segments)),
            use_in_admin: true,
        })
    }
}
