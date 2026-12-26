use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    Collection, Document, Function, GenerateInstructions, Req, Response, Result, UploadHandlerArgs,
    UploadInstructions, Value, json,
};
use cargohold_files::{
    AdminHandler, CloudAdapter, CloudFile, CloudFolder, CloudUpload, serve_object,
};
use jiff::Timestamp;

use super::{
    overwrite::{Source, may_overwrite},
    segments::{STEP, VercelBlobSegments},
    store::{Put, Store},
    token::{Permission, client_token},
};
use crate::ClientUploads;

const TOKEN_LIFETIME: i64 = 30_000;

#[derive(Clone)]
pub struct VercelBlobAdapter {
    pub client_uploads: ClientUploads,
    pub sources: Arc<[Source]>,
    pub store: Arc<Store>,
}

impl VercelBlobAdapter {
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
        let allow_overwrite =
            may_overwrite(&req, &self.sources, &folder, &upload, override_access).await?;
        let reserved = match allow_overwrite {
            true => folder.overwrite(&req, &upload)?,
            false => folder.reserve(&req, &upload, None).await?,
        };
        let permission = Permission {
            allow_overwrite,
            max_age: self.store.max_age,
            mime_type: &upload.mime_type,
            pathname: &reserved.key,
            size: upload.filesize,
            valid_until: Timestamp::now().as_millisecond() + TOKEN_LIFETIME,
        };
        let token = client_token(&self.store.token, &permission);
        Ok(json!({
            "name": "uploadToVercelBlob",
            "type": "dispatch",
            "data": { "pathname": reserved.key.as_str(), "token": token },
            "file": {
                "filename": reserved.filename,
                "mimeType": upload.mime_type.as_str(),
                "size": upload.filesize,
                "uploadReference": reserved.upload_reference,
            },
        }))
    }
}

#[async_trait]
impl CloudAdapter for VercelBlobAdapter {
    fn name(&self) -> &str {
        "vercel-blob"
    }

    async fn upload(&self, file: CloudUpload) -> Result<Document> {
        let put = Put {
            allow_overwrite: true,
            content_type: &file.mime_type,
            max_age: self.store.max_age,
            pathname: &file.key,
        };
        self.store.put(&put, file.content).await?;
        Ok(Document::new())
    }

    async fn copy(&self, _req: &Req, from: &str, to: &str) -> Result<()> {
        self.store.copy_file(from, to).await
    }

    async fn delete(&self, _req: &Req, key: &str) -> Result<()> {
        self.store.delete(&self.store.url_of(key), None).await
    }

    async fn serve(&self, folder: &CloudFolder, args: UploadHandlerArgs) -> Result<Response> {
        let key = folder.key_of(&args).await?;
        Ok(serve_object(&*self.store, &key, &args).await)
    }

    fn url(&self, file: &CloudFile) -> Option<String> {
        Some(self.store.url_of(&file.key))
    }

    fn admin_handler(&self) -> Option<AdminHandler> {
        Some(AdminHandler {
            path: "@payloadcms/storage-vercel-blob/client#VercelBlobClientUploadHandler".into(),
            props: Document::new(),
        })
    }

    fn upload_instructions(
        &self,
        _collection: &Collection,
        folder: &CloudFolder,
    ) -> Option<UploadInstructions> {
        if !self.client_uploads.is_enabled {
            return None;
        }
        let segments = VercelBlobSegments {
            adapter: self.clone(),
            folder: folder.clone(),
            step: STEP,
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
