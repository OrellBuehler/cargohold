use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use async_trait::async_trait;
use cargohold_contracts::{
    CompletedUpload, Document, Error, Req, ReservedObject, Result, Segment, SegmentLimits,
    SegmentRequest, SegmentedUpload, SegmentedUploads, StoredSegment, UploadRequest, document,
};
use cargohold_files::CloudFolder;
use http::StatusCode;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use url::Url;

use super::{
    adapter::VercelBlobAdapter,
    store::{API_VERSION, Parts, Put, Store},
    token::{Permission, client_token},
};
use crate::{
    answer::rejected,
    canonical::{encode_path, encode_query},
    content::each,
    staging::{part_number, part_path, parts_folder},
};

const AT_ONCE: usize = 4;
const DELETED_AT_ONCE: usize = 100;
const MIB: u64 = 1024 * 1024;
const MOST_SEGMENTS: u64 = 10_000;
const STAGED_AGE: u64 = 60;
pub const STEP: Duration = Duration::from_secs(10);

pub struct VercelBlobSegments {
    pub adapter: VercelBlobAdapter,
    pub folder: CloudFolder,
    pub step: Duration,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct State {
    #[serde(skip_serializing_if = "Option::is_none")]
    completion: Option<Parts>,
    content_type: String,
}

fn rejection(error: Error) -> Error {
    let (reason, status) = match &*error.name {
        "forbidden" => ("BlobAccessError", StatusCode::FORBIDDEN),
        "store_not_found" => ("BlobStoreNotFoundError", StatusCode::NOT_FOUND),
        "store_suspended" => ("BlobStoreSuspendedError", StatusCode::FORBIDDEN),
        _ => return error,
    };
    rejected(reason, status)
}

async fn staged_part(store: &Store, path: &str, segment: StoredSegment) -> Result<bytes::Bytes> {
    let StoredSegment { number, size } = segment;
    let url = format!("{}/{}", store.base_url, encode_path(path));
    let response = store.download(Url::parse(&url)?, None).await?;
    let status = response.status();
    if !status.is_success() {
        let message = format!("Vercel Blob staged part {number} is not readable ({status}).");
        return Err(Error::internal(message));
    }
    let limit = usize::try_from(size)?.saturating_add(1);
    let body = response.into_body().collect(limit).await;
    let body = body.ok().filter(|body| body.len() as u64 == size);
    body.ok_or_else(|| {
        let message = format!("Vercel Blob staged part {number} does not have its listed size.");
        Error::internal(message)
    })
}

impl VercelBlobSegments {
    async fn assemble(
        &self,
        object: &ReservedObject,
        put: &Put<'_>,
        parts: &mut Parts,
        segments: &[StoredSegment],
    ) -> Result<bool> {
        let is_missing = |segment: &&StoredSegment| !parts.has(segment.number);
        let mut missing: Vec<_> = segments.iter().filter(is_missing).copied().collect();
        missing.sort_by_key(|segment| segment.number);
        let stop_at = Instant::now() + self.step;
        let has_started = Arc::new(AtomicBool::new(false));
        let missing = missing.into_iter().map(|segment| {
            let path = part_path(object, segment.number)?;
            Ok((segment, path, put.part_call(parts, segment.number)))
        });
        let missing: Result<Vec<_>> = missing.collect();
        let copied = each(missing?, AT_ONCE, |(segment, path, call)| {
            let (store, has_started) = (self.adapter.store.clone(), has_started.clone());
            async move {
                if has_started.swap(true, Ordering::Relaxed) && Instant::now() >= stop_at {
                    return Ok(None);
                }
                let body = staged_part(&store, &path, segment).await?;
                store.put_part(call, segment.number, body).await.map(Some)
            }
        });
        parts.parts.extend(copied.await?.into_iter().flatten());
        let is_done = parts.parts.len() >= segments.len();
        if is_done {
            self.adapter.store.join_parts(put, parts).await?;
        }
        Ok(is_done)
    }
}

#[async_trait]
impl SegmentedUploads for VercelBlobSegments {
    fn limits(&self) -> SegmentLimits {
        SegmentLimits {
            is_ordered: false,
            maximum_concurrency: 8,
            maximum_object_size: MOST_SEGMENTS * 64 * MIB,
            maximum_segment_count: MOST_SEGMENTS,
            maximum_segment_size: 64 * MIB,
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
        let object = self.folder.reserve(req, upload, None).await?.into();
        let store = &self.adapter.store;
        let found = store.list(&parts_folder(&object), Some(1), None).await;
        found.map_err(rejection)?;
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
        let store = &self.adapter.store;
        let valid_until = Timestamp::now().as_millisecond() + i64::try_from(expires_in)? * 1000;
        let requests = segments.iter().map(|Segment { end, number, start }| {
            let pathname = part_path(upload.object, *number)?;
            let permission = Permission {
                allow_overwrite: true,
                max_age: STAGED_AGE,
                mime_type: "",
                pathname: &pathname,
                size: end - start,
                valid_until,
            };
            let token = client_token(&store.token, &permission);
            let query = encode_query([("pathname".into(), pathname.as_str().into())]);
            Ok(SegmentRequest {
                headers: document! {
                    "authorization": format!("Bearer {token}"),
                    "x-api-version": API_VERSION,
                    "x-content-type": "application/octet-stream",
                    "x-vercel-blob-access": "public",
                },
                method: "PUT".into(),
                number: *number,
                url: format!("{}/?{query}", store.api_url),
            })
        });
        requests.collect()
    }

    async fn stored_segments(&self, upload: SegmentedUpload<'_>) -> Result<Vec<StoredSegment>> {
        let folder = parts_folder(upload.object);
        let staged = self.adapter.store.list_all(&folder).await?;
        let parts = staged.iter().filter_map(|part| {
            Some(StoredSegment {
                number: part_number(upload.object, &part.pathname)?,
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
        let (store, key) = (&self.adapter.store, &upload.object.storage_file_path);
        let State {
            completion,
            content_type,
        } = serde_json::from_value(upload.state.clone().into())?;
        let put = Put {
            allow_overwrite: false,
            content_type: &content_type,
            max_age: store.max_age,
            pathname: key,
        };
        let is_resumed = completion.is_some();
        let mut parts = match completion {
            Some(parts) => parts,
            None => store.start_parts(&put).await?,
        };
        let assembled = self.assemble(upload.object, &put, &mut parts, segments);
        let completion = match assembled.await {
            Ok(true) => {
                self.clean_segments(upload).await?;
                let stored = store.find(key).await?;
                let stored = stored.ok_or_else(|| {
                    Error::internal("Vercel Blob did not store the assembled upload.")
                })?;
                return Ok(CompletedUpload::Stored { size: stored.size });
            }
            Ok(false) => Some(parts),
            Err(error) if is_resumed && error.name == "not_found" => None,
            Err(error) => return Err(error),
        };
        let state = State {
            completion,
            content_type,
        };
        let state = serde_json::from_value(serde_json::to_value(state)?)?;
        Ok(CompletedUpload::Continues(state))
    }

    async fn abort(&self, upload: SegmentedUpload<'_>) -> Result<()> {
        self.clean_segments(upload).await?;
        let (store, key) = (&self.adapter.store, &upload.object.storage_file_path);
        match store.find(key).await? {
            Some(_) => store.delete(key, None).await,
            None => Ok(()),
        }
    }

    fn reports_size(&self) -> bool {
        true
    }

    async fn stored_size(&self, upload: SegmentedUpload<'_>) -> Result<Option<u64>> {
        let found = self.adapter.store.find(&upload.object.storage_file_path);
        Ok(found.await?.map(|found| found.size))
    }

    fn cleans_segments(&self) -> bool {
        true
    }

    async fn clean_segments(&self, upload: SegmentedUpload<'_>) -> Result<()> {
        let store = &self.adapter.store;
        let staged = store.list_all(&parts_folder(upload.object)).await?;
        let places: Vec<_> = staged.iter().map(|part| part.url.as_str()).collect();
        for places in places.chunks(DELETED_AT_ONCE) {
            store.delete_all(places).await?;
        }
        Ok(())
    }
}
