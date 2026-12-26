use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    Collection, Document, Function, GenerateInstructions, Req, Response, Result, UploadHandlerArgs,
    UploadInstructions, Value, json,
};
use cargohold_files::{
    AdminHandler, CloudAdapter, CloudFile, CloudFolder, CloudUpload, serve_object,
};

use super::{ContainerAccess, container::Container, copy::copy, segments::AzureSegments};
use crate::ClientUploads;

#[derive(Clone)]
pub struct AzureAdapter {
    pub base_url: String,
    pub client_uploads: ClientUploads,
    pub container: Arc<Container>,
    pub new_container: Option<ContainerAccess>,
}

impl AzureAdapter {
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
        let url = self
            .container
            .upload_url(&reserved.key, &upload.mime_type)?;
        Ok(json!({
            "name": "uploadToAzure",
            "type": "dispatch",
            "data": { "url": url.as_str() },
            "file": {
                "filename": reserved.filename,
                "mimeType": upload.mime_type,
                "size": upload.filesize,
                "uploadReference": reserved.upload_reference,
            },
        }))
    }
}

#[async_trait]
impl CloudAdapter for AzureAdapter {
    fn name(&self) -> &str {
        "azure"
    }

    async fn init(&self) -> Result<()> {
        match self.new_container {
            Some(access) => self.container.create(access).await,
            None => Ok(()),
        }
    }

    async fn upload(&self, file: CloudUpload) -> Result<Document> {
        let CloudUpload {
            content,
            key,
            mime_type,
            ..
        } = file;
        self.container.upload(&key, content, &mime_type).await?;
        Ok(Document::new())
    }

    async fn copy(&self, _req: &Req, from: &str, to: &str) -> Result<()> {
        copy(&self.container, from, to).await
    }

    async fn delete(&self, _req: &Req, key: &str) -> Result<()> {
        self.container.delete(key, None).await
    }

    async fn serve(&self, folder: &CloudFolder, args: UploadHandlerArgs) -> Result<Response> {
        let key = folder.key_of(&args).await?;
        Ok(serve_object(&*self.container, &key, &args).await)
    }

    fn url(&self, file: &CloudFile) -> Option<String> {
        let (base, container) = (&self.base_url, &self.container.name);
        Some(format!("{base}/{container}/{}", file.path()))
    }

    fn admin_handler(&self) -> Option<AdminHandler> {
        Some(AdminHandler {
            path: "@payloadcms/storage-azure/client#AzureClientUploadHandler".into(),
            props: Document::new(),
        })
    }

    fn upload_instructions(
        &self,
        collection: &Collection,
        folder: &CloudFolder,
    ) -> Option<UploadInstructions> {
        let upload = collection.upload.get()?;
        if !self.client_uploads.is_enabled || !upload.allow_restricted_file_types {
            return None;
        }
        let segments = AzureSegments {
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
