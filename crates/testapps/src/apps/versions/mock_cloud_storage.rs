use cargohold::{
    CloudAdapter, CloudFolder, CloudUpload, Document, Req, Response, Result, UploadHandlerArgs,
};
use http::StatusCode;

pub struct MockCloudStorage;

#[async_trait::async_trait]
impl CloudAdapter for MockCloudStorage {
    fn name(&self) -> &str {
        "mock-cloud-storage-adapter"
    }

    async fn upload(&self, upload: CloudUpload) -> Result<Document> {
        Ok(upload.doc)
    }

    async fn copy(&self, _req: &Req, _from: &str, _to: &str) -> Result<()> {
        Ok(())
    }

    async fn delete(&self, _req: &Req, _key: &str) -> Result<()> {
        Ok(())
    }

    async fn serve(&self, _folder: &CloudFolder, _args: UploadHandlerArgs) -> Result<Response> {
        Ok(http::Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body("Not found".into())?)
    }
}
