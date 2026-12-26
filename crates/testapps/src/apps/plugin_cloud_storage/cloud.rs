use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use bytes::Bytes;
use cargohold::{
    CloudAdapter, CloudCollection, CloudFile, CloudFolder, CloudStorage, CloudUpload, Collection,
    Document, DocumentExt, Error, Function, GenerateInstructions, Req, Response, Result,
    UploadHandlerArgs, UploadInstructions, document, js_date_string, json,
};
use http::StatusCode;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Metadata,
    Public,
    Referenced,
    Versioned,
}

#[derive(Clone)]
struct TestCloud {
    files: Arc<Mutex<HashMap<String, Bytes>>>,
    kind: Kind,
}

impl TestCloud {
    fn new(kind: Kind) -> Self {
        Self {
            files: Arc::default(),
            kind,
        }
    }
}

#[async_trait::async_trait]
impl CloudAdapter for TestCloud {
    fn name(&self) -> &str {
        match self.kind {
            Kind::Metadata => "test-metadata-adapter",
            Kind::Public => "test-public-cloud",
            Kind::Referenced => "test-referenced-cloud",
            Kind::Versioned => "test-cloud",
        }
    }

    async fn upload(&self, upload: CloudUpload) -> Result<Document> {
        let data = upload.bytes().await?;
        self.files.lock().unwrap().insert(upload.key.clone(), data);
        if self.kind != Kind::Metadata {
            return Ok(document! { "storageMarker": upload.key });
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
        let name = upload.doc.text("filename").unwrap_or(&upload.filename);
        let metadata = document! {
            "bucketName": "test-bucket",
            "customStorageId": format!("storage-{now}"),
            "objectKey": name,
            "processingStatus": "completed",
            "storageProvider": "test-adapter",
            "uploadTimestamp": js_date_string(now as i64),
            "uploadVersion": "1.0.0",
        };
        Ok(upload.doc.into_iter().chain(metadata).collect())
    }

    async fn copy(&self, _req: &Req, from: &str, to: &str) -> Result<()> {
        let mut files = self.files.lock().unwrap();
        let Some(data) = files.get(from).cloned() else {
            return Err(Error::internal("Cloud source does not exist"));
        };
        if files.contains_key(to) {
            let message = format!("Storage destination already exists: {to}");
            return Err(Error::api(message, StatusCode::CONFLICT));
        }
        files.insert(to.into(), data);
        Ok(())
    }

    async fn delete(&self, _req: &Req, key: &str) -> Result<()> {
        self.files.lock().unwrap().remove(key);
        Ok(())
    }

    async fn serve(&self, folder: &CloudFolder, args: UploadHandlerArgs) -> Result<Response> {
        let key = folder.key_of(&args).await?;
        let data = self.files.lock().unwrap().get(&key).cloned();
        Ok(match data.filter(|_| self.kind != Kind::Metadata) {
            Some(data) => http::Response::builder()
                .header("content-length", data.len())
                .body(data.into())?,
            None => http::Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body("Not found".into())?,
        })
    }

    fn url(&self, file: &CloudFile) -> Option<String> {
        let url = || format!("https://files.example.test/{}", file.path());
        (self.kind == Kind::Public).then(url)
    }

    fn upload_instructions(
        &self,
        _collection: &Collection,
        _folder: &CloudFolder,
    ) -> Option<UploadInstructions> {
        let generate = |args: GenerateInstructions| {
            let upload = args.upload;
            json!({
                "name": "uploadToTestCloud",
                "type": "dispatch",
                "file": {
                    "filename": upload.filename,
                    "mimeType": upload.mime_type,
                    "size": upload.filesize,
                    "uploadReference": {},
                },
            })
        };
        (self.kind == Kind::Referenced).then(|| UploadInstructions {
            generate: Function::new(generate),
            requires_receipt: false,
            segments: None,
            use_in_admin: false,
        })
    }
}

pub fn disabled() -> CloudStorage {
    CloudStorage::new()
        .collection("media-with-disabled-plugin", CloudCollection::new())
        .enabled(false)
}

pub fn test_metadata() -> CloudStorage {
    let options = CloudCollection::new()
        .adapter(TestCloud::new(Kind::Metadata))
        .prefix("test-metadata");
    CloudStorage::new().collection("test-metadata", options)
}

pub fn public() -> CloudCollection {
    CloudCollection::new()
        .adapter(TestCloud::new(Kind::Public))
        .disable_payload_access_control(true)
}

pub fn versioned() -> CloudStorage {
    let options = |kind| CloudCollection::new().adapter(TestCloud::new(kind));
    CloudStorage::new()
        .collection("referenced-cloud-media", options(Kind::Referenced))
        .collection("unversioned-cloud-media", options(Kind::Versioned))
        .collection("versioned-cloud-media", options(Kind::Versioned))
        .collection("versioned-converted-cloud-media", options(Kind::Versioned))
        .collection("versioned-public-cloud-media", public())
        .collection("versioned-public-variant-cloud-media", public())
}
