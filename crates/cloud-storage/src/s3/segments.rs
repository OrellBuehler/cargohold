use async_trait::async_trait;
use cargohold_contracts::{
    CompletedUpload, Document, DocumentExt, Error, Req, ReservedObject, Result, Segment,
    SegmentLimits, SegmentRequest, SegmentedUpload, SegmentedUploads, StoredSegment, UploadRequest,
    document,
};
use cargohold_files::CloudFolder;
use http::{Method, StatusCode, header::CONTENT_TYPE};

use super::{
    adapter::S3Adapter,
    bucket::{Call, failed, size_of},
    upload::{Part, acl, complete_parts},
};
use crate::{answer::Answer, xml};

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;
const MISSING: [&str; 3] = ["NoSuchKey", "NoSuchUpload", "NotFound"];

pub struct S3Segments {
    pub adapter: S3Adapter,
    pub folder: CloudFolder,
}

fn upload_id<'a>(upload: SegmentedUpload<'a>) -> Result<&'a str> {
    let id = upload.state.text("uploadId");
    id.ok_or_else(|| Error::internal("The S3 upload has no ID."))
}

impl S3Segments {
    async fn parts(&self, upload: SegmentedUpload<'_>) -> Result<Vec<(Part, u64)>> {
        let key = &upload.object.storage_file_path;
        let mut parts = Vec::new();
        let mut last = None;
        loop {
            let mut call = Call::new(Method::GET, key).query("uploadId", upload_id(upload)?);
            if let Some(last) = last {
                call = call.query("part-number-marker", last);
            }
            let answer = self.adapter.bucket.call(call).await?;
            let page = answer.text();
            for part in xml::all(page, "Part") {
                let number = |name: &str| xml::text(part, name).and_then(|text| text.parse().ok());
                if let (Some(number), Some(size)) = (number("PartNumber"), number("Size")) {
                    let etag = xml::text(part, "ETag").unwrap_or_default();
                    parts.push((Part { etag, number }, size));
                }
            }
            last = match xml::text(page, "IsTruncated").as_deref() {
                Some("true") => xml::text(page, "NextPartNumberMarker"),
                _ => None,
            };
            if last.is_none() {
                return Ok(parts);
            }
        }
    }

    async fn remove(&self, call: Call<'_>) -> Result<()> {
        match self.adapter.bucket.call(call).await {
            Err(error) if !MISSING.contains(&&*error.name) => Err(error),
            _ => Ok(()),
        }
    }
}

#[async_trait]
impl SegmentedUploads for S3Segments {
    fn limits(&self) -> SegmentLimits {
        SegmentLimits {
            is_ordered: false,
            maximum_concurrency: 8,
            maximum_object_size: 5 * 1024 * GIB,
            maximum_segment_count: 10_000,
            maximum_segment_size: 5 * GIB,
            minimum_segment_size: 5 * MIB,
            recommended_segment_size: None,
            segment_size_granularity: 1,
        }
    }

    async fn authorize(&self, req: &Req, collection: &str) -> Result<()> {
        self.adapter.client_uploads.check(req, collection).await
    }

    async fn initiate(
        &self,
        req: &Req,
        upload: &UploadRequest,
    ) -> Result<(ReservedObject, Document)> {
        let reserved = self.folder.reserve(req, upload, None).await?;
        let mut call = Call::new(Method::POST, &reserved.key)
            .header(CONTENT_TYPE.as_str(), &upload.mime_type)
            .query("uploads", "");
        call.headers.extend(acl(self.adapter.acl));
        let answer = Answer::read(self.adapter.bucket.send(call).await?).await?;
        if !answer.status.is_success() {
            return Err(answer.rejection(failed(&answer)));
        }
        let id = xml::text(answer.text(), "UploadId").filter(|id| !id.is_empty());
        let id =
            id.ok_or_else(|| Error::internal("S3 multipart upload could not be initiated."))?;
        Ok((reserved.into(), document! { "uploadId": id }))
    }

    async fn segment_requests(
        &self,
        upload: SegmentedUpload<'_>,
        _collection: &str,
        _mime_type: &str,
        expires_in: u64,
        segments: &[Segment],
    ) -> Result<Vec<SegmentRequest>> {
        let mut requests = Vec::new();
        for Segment { end, number, start } in segments {
            let call = Call::new(Method::PUT, &upload.object.storage_file_path)
                .header("content-length", (end - start).to_string())
                .query("partNumber", number.to_string())
                .query("uploadId", upload_id(upload)?)
                .query("x-id", "UploadPart");
            let url = self.adapter.bucket.presign(call, expires_in).await?;
            requests.push(SegmentRequest {
                headers: Document::new(),
                method: "PUT".into(),
                number: *number,
                url: url.into(),
            });
        }
        Ok(requests)
    }

    async fn stored_segments(&self, upload: SegmentedUpload<'_>) -> Result<Vec<StoredSegment>> {
        let parts = self.parts(upload).await?.into_iter();
        let parts = parts.map(|(Part { number, .. }, size)| StoredSegment { number, size });
        Ok(parts.collect())
    }

    async fn complete(
        &self,
        upload: SegmentedUpload<'_>,
        _segments: &[StoredSegment],
    ) -> Result<CompletedUpload> {
        let (bucket, key) = (&self.adapter.bucket, &upload.object.storage_file_path);
        let parts = self.parts(upload).await?.into_iter();
        let parts: Vec<_> = parts.map(|(part, _)| part).collect();
        complete_parts(bucket, key, upload_id(upload)?, &parts, false).await?;
        let stored = bucket.head(key).await?;
        let size = stored.as_ref().and_then(size_of).unwrap_or_default();
        Ok(CompletedUpload::Stored { size })
    }

    async fn abort(&self, upload: SegmentedUpload<'_>) -> Result<()> {
        let delete = || Call::new(Method::DELETE, &upload.object.storage_file_path);
        let id = upload_id(upload)?;
        self.remove(delete().query("uploadId", id)).await?;
        self.remove(delete()).await
    }

    fn reports_size(&self) -> bool {
        true
    }

    async fn stored_size(&self, upload: SegmentedUpload<'_>) -> Result<Option<u64>> {
        let call = Call::new(Method::HEAD, &upload.object.storage_file_path);
        let response = self.adapter.bucket.send(call).await?;
        match response.status() {
            StatusCode::NOT_FOUND | StatusCode::FORBIDDEN => Ok(None),
            status if status.is_success() => Ok(size_of(response.headers())),
            _ => Err(failed(&Answer::read(response).await?)),
        }
    }
}
