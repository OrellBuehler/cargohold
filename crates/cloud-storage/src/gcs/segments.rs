use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    CompletedUpload, Document, DocumentExt, Error, Req, ReservedObject, Result, Segment,
    SegmentLimits, SegmentRequest, SegmentedUpload, SegmentedUploads, StoredSegment, UploadRequest,
    document,
};
use cargohold_files::CloudFolder;
use tracing::warn;

use super::{
    adapter::GcsAdapter,
    bucket::{Bucket, Object},
};
use crate::{
    content::each,
    staging::{attempt, part_number, part_path, parts_folder},
};

const AT_ONCE: usize = 8;
const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;
const MOST_SOURCES: usize = 32;

pub struct GcsSegments {
    pub adapter: GcsAdapter,
    pub folder: CloudFolder,
}

async fn compose(
    bucket: &Arc<Bucket>,
    object: &ReservedObject,
    content_type: &str,
    mut sources: Vec<Object>,
) -> Result<()> {
    let attempt = attempt()?;
    let mut round = 1;
    while sources.len() > MOST_SOURCES {
        let groups = sources.chunks(MOST_SOURCES).map(<[_]>::to_vec);
        let run = |(group, number): (Vec<Object>, usize)| {
            let bucket = bucket.clone();
            let folder = parts_folder(object);
            let name = format!("{folder}composed-{attempt}-{round}-{number}");
            async move { bucket.compose(&group, &name, None).await }
        };
        sources = each(groups.zip(1..), AT_ONCE, run).await?;
        round += 1;
    }
    let key = &object.storage_file_path;
    bucket.compose(&sources, key, Some(content_type)).await?;
    Ok(())
}

#[async_trait]
impl SegmentedUploads for GcsSegments {
    fn limits(&self) -> SegmentLimits {
        SegmentLimits {
            is_ordered: false,
            maximum_concurrency: 8,
            maximum_object_size: 5 * 1024 * GIB,
            maximum_segment_count: 10_000,
            maximum_segment_size: 5 * GIB,
            minimum_segment_size: 1,
            recommended_segment_size: Some(32 * MIB),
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
        let object = self.folder.reserve(req, upload, None).await?.into();
        self.adapter.bucket.check(&parts_folder(&object)).await?;
        let state = document! { "contentType": upload.mime_type.as_str() };
        Ok((object, state))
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
        for Segment { number, .. } in segments {
            let path = part_path(upload.object, *number)?;
            let url = self.adapter.bucket.presign(&path, &[], expires_in).await?;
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
        let folder = parts_folder(upload.object);
        let found = self.adapter.bucket.list(&folder).await?;
        let parts = found.iter().filter_map(|part| {
            Some(StoredSegment {
                number: part_number(upload.object, &part.name)?,
                size: part.size,
            })
        });
        Ok(parts.collect())
    }

    async fn complete(
        &self,
        upload: SegmentedUpload<'_>,
        segments: &[StoredSegment],
    ) -> Result<CompletedUpload> {
        let (bucket, object) = (&self.adapter.bucket, upload.object);
        let stored = bucket.list(&parts_folder(object)).await?;
        let mut segments = segments.to_vec();
        segments.sort_by_key(|segment| segment.number);
        let mut sources = Vec::new();
        for StoredSegment { number, size } in segments {
            let mut parts = stored.iter();
            let part = parts.find(|part| part_number(object, &part.name) == Some(number));
            let part = part.filter(|part| part.size == size).ok_or_else(|| {
                let message = format!("GCS staged part {number} does not have its listed size.");
                Error::internal(message)
            })?;
            sources.push(part.clone());
        }
        let content_type = upload.state.text("contentType").unwrap_or_default();
        compose(bucket, object, content_type, sources).await?;
        let size = bucket.size(&object.storage_file_path).await?;
        let size = size.ok_or_else(|| Error::internal("GCS did not store the composed upload."))?;
        if let Err(cause) = self.clean_segments(upload).await {
            let path = &object.storage_file_path;
            warn!("Could not remove the staged parts of {path}: {cause:?}");
        }
        Ok(CompletedUpload::Stored { size })
    }

    async fn abort(&self, upload: SegmentedUpload<'_>) -> Result<()> {
        self.clean_segments(upload).await?;
        let key = &upload.object.storage_file_path;
        self.adapter.bucket.delete(key, None).await
    }

    fn reports_size(&self) -> bool {
        true
    }

    async fn stored_size(&self, upload: SegmentedUpload<'_>) -> Result<Option<u64>> {
        let key = &upload.object.storage_file_path;
        self.adapter.bucket.size(key).await
    }

    fn cleans_segments(&self) -> bool {
        true
    }

    async fn clean_segments(&self, upload: SegmentedUpload<'_>) -> Result<()> {
        let folder = parts_folder(upload.object);
        let staged = self.adapter.bucket.list(&folder).await?;
        let delete = |staged: Object| {
            let bucket = self.adapter.bucket.clone();
            async move { bucket.delete(&staged.name, None).await }
        };
        each(staged, AT_ONCE, delete).await.map(drop)
    }
}
