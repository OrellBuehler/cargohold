use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    Body, Collection, Document, Function, GenerateInstructions, Req, Response, Result,
    UploadHandlerArgs, UploadInstructions, Value, json,
};
use cargohold_files::{CloudAdapter, CloudFile, CloudFolder, CloudUpload, Reserved, serve_object};
use http::{HeaderValue, Method, StatusCode, header::LOCATION};

use super::{
    Acl, Download, SignedDownloads,
    bucket::{Bucket, Call},
    copy::copy,
    sign::encode_path,
    upload::{acl, upload},
};
use crate::ClientUploads;

const UPLOAD_LIFETIME: u64 = 600;

#[derive(Clone)]
pub struct S3Adapter {
    pub acl: Option<Acl>,
    pub bucket: Arc<Bucket>,
    pub client_uploads: ClientUploads,
    pub downloads: SignedDownloads,
}

impl S3Adapter {
    async fn uses_signed_url(&self, args: &UploadHandlerArgs) -> Result<bool> {
        if !self.downloads.is_enabled || args.upload_reference.is_some() || args.transform {
            return Ok(false);
        }
        match &self.downloads.should_use_signed_url {
            Some(decide) => {
                let download = Download {
                    collection: args.collection.clone(),
                    filename: args.filename.clone(),
                    req: args.req.clone(),
                };
                decide.call(download).await
            }
            None => Ok(true),
        }
    }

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
        let limit = req.cms.config.upload.limits.get("fileSize");
        let limit = limit.and_then(Value::as_f64).filter(|limit| *limit > 0.0);
        let Reserved {
            filename,
            key,
            upload_reference,
            ..
        } = folder.reserve(&req, &upload, None).await?;
        let mut call = Call::new(Method::PUT, &key)
            .header("content-type", upload.mime_type.as_str())
            .header("if-none-match", "*")
            .query("x-id", "PutObject");
        if limit.is_some_and(f64::is_finite) {
            call = call.header("content-length", upload.filesize.to_string());
        }
        call.query.extend(acl(self.acl));
        let url = self.bucket.presign(call, UPLOAD_LIFETIME).await?;
        Ok(json!({
            "type": "http",
            "file": {
                "filename": filename,
                "mimeType": upload.mime_type.as_str(),
                "size": upload.filesize,
                "uploadReference": upload_reference,
            },
            "request": {
                "headers": {
                    "Content-Length": upload.filesize.to_string(),
                    "Content-Type": upload.mime_type.as_str(),
                    "If-None-Match": "*",
                },
                "method": "PUT",
                "url": url.as_str(),
            },
        }))
    }
}

#[async_trait]
impl CloudAdapter for S3Adapter {
    fn name(&self) -> &str {
        "s3"
    }

    async fn upload(&self, file: CloudUpload) -> Result<Document> {
        let CloudUpload {
            content,
            key,
            mime_type,
            ..
        } = file;
        upload(&self.bucket, &key, content, &mime_type, self.acl).await?;
        Ok(Document::new())
    }

    async fn copy(&self, _req: &Req, from: &str, to: &str) -> Result<()> {
        copy(&self.bucket, from, to, self.acl).await
    }

    async fn delete(&self, _req: &Req, key: &str) -> Result<()> {
        let call = Call::new(Method::DELETE, key);
        self.bucket.call(call).await.map(drop)
    }

    async fn serve(&self, folder: &CloudFolder, args: UploadHandlerArgs) -> Result<Response> {
        let key = folder.key_of(&args).await?;
        if !self.uses_signed_url(&args).await? {
            return Ok(serve_object(&*self.bucket, &key, &args).await);
        }
        let call = Call::new(Method::GET, &key).query("x-id", "GetObject");
        let url = self.bucket.presign(call, self.downloads.expires_in).await?;
        let mut response = Response::new(Body::Empty);
        *response.status_mut() = StatusCode::FOUND;
        let location = HeaderValue::from_str(url.as_str())?;
        response.headers_mut().insert(LOCATION, location);
        Ok(response)
    }

    fn url(&self, file: &CloudFile) -> Option<String> {
        let endpoint = self.bucket.endpoint().ok()?;
        let bucket = encode_path(self.bucket.name());
        Some(format!("{endpoint}/{bucket}/{}", file.path()))
    }

    fn upload_instructions(
        &self,
        _collection: &Collection,
        folder: &CloudFolder,
    ) -> Option<UploadInstructions> {
        if !self.client_uploads.is_enabled {
            return None;
        }
        let (adapter, folder) = (self.clone(), folder.clone());
        let generate = move |args: GenerateInstructions| {
            let (adapter, folder) = (adapter.clone(), folder.clone());
            async move { adapter.instructions(folder, args).await }
        };
        Some(UploadInstructions {
            generate: Function::new(generate),
            requires_receipt: true,
            segments: None,
            use_in_admin: true,
        })
    }
}
