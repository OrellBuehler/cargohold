use std::sync::Arc;

use async_trait::async_trait;
use cargohold::{
    CompletedUpload, Config, Document, Error, Req, ReservedObject, Result, Segment, SegmentLimits,
    SegmentRequest, SegmentedUpload, SegmentedUploads, StorageAdapter, StoredSegment,
    UploadRequest,
};
use http::StatusCode;

pub struct FailInitiation;

struct Failing(Arc<dyn SegmentedUploads>);

impl StorageAdapter for FailInitiation {
    fn name(&self) -> &str {
        "fail-initiation"
    }

    fn init(&self, mut config: Config) -> Result<Config> {
        let mut collections = config.collections.iter_mut();
        let videos = collections.find(|collection| collection.slug == "videos");
        let upload = videos.and_then(|videos| videos.upload.get_mut());
        let instructions = upload.and_then(|upload| upload.upload_instructions.as_mut());
        if let Some(instructions) = instructions
            && let Some(segments) = instructions.segments.take()
        {
            instructions.segments = Some(Arc::new(Failing(segments)));
        }
        Ok(config)
    }
}

#[async_trait]
impl SegmentedUploads for Failing {
    fn limits(&self) -> SegmentLimits {
        self.0.limits()
    }

    async fn authorize(&self, req: &Req, collection: &str) -> Result<()> {
        self.0.authorize(req, collection).await
    }

    async fn initiate(
        &self,
        req: &Req,
        upload: &UploadRequest,
    ) -> Result<(ReservedObject, Document)> {
        let failure = req.headers.get("x-fail-initiate");
        match failure.map(|failure| failure.as_bytes()) {
            Some(b"permanent") => Err(Error::api(
                "The bucket rejected the upload.",
                StatusCode::BAD_REQUEST,
            )),
            Some(b"temporary") => Err(Error::internal("Network unavailable")),
            _ => self.0.initiate(req, upload).await,
        }
    }

    async fn segment_requests(
        &self,
        upload: SegmentedUpload<'_>,
        collection: &str,
        mime_type: &str,
        expires_in: u64,
        segments: &[Segment],
    ) -> Result<Vec<SegmentRequest>> {
        let requests = self
            .0
            .segment_requests(upload, collection, mime_type, expires_in, segments);
        requests.await
    }

    async fn stored_segments(&self, upload: SegmentedUpload<'_>) -> Result<Vec<StoredSegment>> {
        self.0.stored_segments(upload).await
    }

    async fn complete(
        &self,
        upload: SegmentedUpload<'_>,
        segments: &[StoredSegment],
    ) -> Result<CompletedUpload> {
        self.0.complete(upload, segments).await
    }

    async fn abort(&self, upload: SegmentedUpload<'_>) -> Result<()> {
        self.0.abort(upload).await
    }

    fn reports_size(&self) -> bool {
        self.0.reports_size()
    }

    async fn stored_size(&self, upload: SegmentedUpload<'_>) -> Result<Option<u64>> {
        self.0.stored_size(upload).await
    }
}
