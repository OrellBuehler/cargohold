use std::time::Duration;

use async_trait::async_trait;
use base64::{Engine, prelude::BASE64_STANDARD};
use cargohold_contracts::{
    CompletedUpload, Document, DocumentExt, Error, Req, ReservedObject, Result, Segment,
    SegmentLimits, SegmentRequest, SegmentedUpload, SegmentedUploads, StoredSegment, UploadRequest,
    document,
};
use cargohold_files::CloudFolder;
use http::StatusCode;
use jiff::{SignedDuration, Timestamp};
use url::Url;

use super::{
    adapter::AzureAdapter,
    container::{Container, length_in},
};
use crate::{
    answer::{header, rejected},
    canonical::encode,
    staging::{number_in, staging_path},
};

const COPY_CHECKS: Duration = Duration::from_secs(1);
const COPY_LIFETIME: SignedDuration = SignedDuration::from_hours(1);
const DIGITS: usize = 6;
const MIB: u64 = 1024 * 1024;
const MISSING: [&str; 2] = ["BlobNotFound", "ContainerNotFound"];
const TIB: u64 = 1024 * 1024 * MIB;

pub struct AzureSegments {
    pub adapter: AzureAdapter,
    pub folder: CloudFolder,
}

fn block_id(number: u64) -> String {
    BASE64_STANDARD.encode(format!("{number:0DIGITS$}"))
}

fn number_of(id: &str) -> Option<u64> {
    let name = String::from_utf8(BASE64_STANDARD.decode(id).ok()?).ok()?;
    number_in(&name, DIGITS)
}

fn signed(
    container: &Container,
    key: &str,
    permission: &str,
    lifetime: SignedDuration,
) -> Result<Url> {
    let now = Timestamp::now();
    let times = (now - SignedDuration::from_mins(1), now + lifetime);
    container.signed_url(key, permission, "", times)
}

async fn copied_size(container: &Container, key: &str) -> Result<u64> {
    loop {
        let found = container.head(key).await?.unwrap_or_default();
        match header(&found, "x-ms-copy-status") {
            Some("success") => return Ok(length_in(&found).unwrap_or_default()),
            Some("pending") => tokio::time::sleep(COPY_CHECKS).await,
            status => {
                let status = status.unwrap_or("unknown");
                let message = format!("Azure could not copy the uploaded blob ({status}).");
                return Err(Error::internal(message));
            }
        }
    }
}

#[async_trait]
impl SegmentedUploads for AzureSegments {
    fn limits(&self) -> SegmentLimits {
        SegmentLimits {
            is_ordered: false,
            maximum_concurrency: 8,
            maximum_object_size: 190 * TIB,
            maximum_segment_count: 50_000,
            maximum_segment_size: 4000 * MIB,
            minimum_segment_size: 1,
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
        if !self.adapter.container.exists().await? {
            return Err(rejected("ContainerNotFound", StatusCode::NOT_FOUND));
        }
        let reserved = self.folder.reserve(req, upload, None).await?;
        let state = document! { "contentType": upload.mime_type.as_str() };
        Ok((reserved.into(), state))
    }

    async fn segment_requests(
        &self,
        upload: SegmentedUpload<'_>,
        _collection: &str,
        _mime_type: &str,
        expires_in: u64,
        segments: &[Segment],
    ) -> Result<Vec<SegmentRequest>> {
        let staging = staging_path(upload.object);
        let lifetime = SignedDuration::try_from(Duration::from_secs(expires_in))?;
        let url = signed(&self.adapter.container, &staging, "w", lifetime)?;
        let signature = url.query().unwrap_or_default();
        let requests = segments.iter().map(|Segment { number, .. }| {
            let mut url = url.clone();
            let id = encode(&block_id(*number));
            url.set_query(Some(&format!("comp=block&blockid={id}&{signature}")));
            SegmentRequest {
                headers: Document::new(),
                method: "PUT".into(),
                number: *number,
                url: url.into(),
            }
        });
        Ok(requests.collect())
    }

    async fn stored_segments(&self, upload: SegmentedUpload<'_>) -> Result<Vec<StoredSegment>> {
        let container = &self.adapter.container;
        let staged = container
            .blocks(&staging_path(upload.object), "all")
            .await?;
        let blocks = match staged {
            Some(blocks) => blocks,
            None => {
                let key = &upload.object.storage_file_path;
                container
                    .blocks(key, "committed")
                    .await?
                    .unwrap_or_default()
            }
        };
        let blocks = blocks.into_iter().filter_map(|(id, size)| {
            Some(StoredSegment {
                number: number_of(&id)?,
                size,
            })
        });
        Ok(blocks.collect())
    }

    async fn complete(
        &self,
        upload: SegmentedUpload<'_>,
        segments: &[StoredSegment],
    ) -> Result<CompletedUpload> {
        let container = &self.adapter.container;
        let (key, staging) = (
            &upload.object.storage_file_path,
            staging_path(upload.object),
        );
        if let Some(existing) = container.head(key).await? {
            match header(&existing, "x-ms-copy-status") {
                Some("pending") => {
                    let message = "Azure is still copying the uploaded blob.";
                    return Err(Error::internal(message));
                }
                Some("aborted" | "failed") => container.delete(key, None).await?,
                _ => {
                    container.delete(&staging, None).await?;
                    let size = length_in(&existing).unwrap_or_default();
                    return Ok(CompletedUpload::Stored { size });
                }
            }
        }
        let mut numbers: Vec<_> = segments.iter().map(|segment| segment.number).collect();
        numbers.sort_unstable();
        let blocks: Vec<_> = numbers.into_iter().map(block_id).collect();
        let mime_type = upload.state.text("contentType").unwrap_or_default();
        let headers = vec![
            ("if-none-match", "*".into()),
            ("x-ms-blob-content-type", mime_type.into()),
        ];
        let joined = container.join_blocks(&staging, &blocks, headers).await;
        joined.map(drop).or_else(|error| match error.status {
            StatusCode::CONFLICT => Ok(()),
            _ => Err(error),
        })?;
        let source = signed(container, &staging, "r", COPY_LIFETIME)?;
        container.copy_from(&source, key).await?;
        let size = copied_size(container, key).await?;
        container.delete(&staging, None).await?;
        Ok(CompletedUpload::Stored { size })
    }

    async fn abort(&self, upload: SegmentedUpload<'_>) -> Result<()> {
        let (container, staging) = (&self.adapter.container, staging_path(upload.object));
        let only_new = vec![("if-none-match", "*".to_owned())];
        let discarded = container.join_blocks(&staging, &[], only_new).await;
        discarded.map(drop).or_else(|error| match error.status {
            _ if MISSING.contains(&&*error.name) => Ok(()),
            StatusCode::CONFLICT => Ok(()),
            _ => Err(error),
        })?;
        container.delete(&staging, None).await?;
        container
            .delete(&upload.object.storage_file_path, None)
            .await
    }
}
