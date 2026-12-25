use cargohold_contracts::{FileContent, Result};
use cargohold_files::Payload;
use http::{Method, header::CONTENT_TYPE};
use tokio::task::JoinSet;
use tracing::error;

use super::{
    Acl,
    bucket::{Bucket, Call},
};
use crate::xml::{self, escape};
use std::sync::Arc;

const PART: u64 = 50 * 1024 * 1024;
const AT_ONCE: usize = 4;

fn part(content: &FileContent, start: u64, length: u64) -> Payload {
    match content {
        FileContent::Bytes(bytes) => {
            let start = start as usize;
            bytes.slice(start..start + length as usize).into()
        }
        FileContent::Path(path) => Payload::File {
            path: path.clone(),
            start,
            length,
        },
    }
}

pub fn acl<'a>(acl: Option<Acl>) -> Option<(&'a str, String)> {
    acl.map(|acl| ("x-amz-acl", acl.as_str().into()))
}

pub async fn upload(
    bucket: &Arc<Bucket>,
    key: &str,
    content: FileContent,
    mime_type: &str,
    own_acl: Option<Acl>,
) -> Result<()> {
    let size = match &content {
        FileContent::Bytes(bytes) => bytes.len() as u64,
        FileContent::Path(path) => tokio::fs::metadata(path).await?.len(),
    };
    if size < PART {
        let mut call = Call::new(Method::PUT, key)
            .header(CONTENT_TYPE.as_str(), mime_type)
            .payload(part(&content, 0, size));
        call.headers.extend(acl(own_acl));
        return bucket.call(call).await.map(drop);
    }
    let mut headers = vec![(CONTENT_TYPE.as_str(), mime_type.to_owned())];
    headers.extend(acl(own_acl));
    let id = create_parts(bucket, key, headers).await?;
    let parts = upload_parts(bucket, key, &id, &content, size).await;
    let result = match parts {
        Ok(parts) => complete_parts(bucket, key, &id, &parts, false).await,
        Err(error) => Err(error),
    };
    if result.is_err() {
        abort_parts(bucket, key, &id).await;
    }
    result.map(drop)
}

async fn upload_parts(
    bucket: &Arc<Bucket>,
    key: &str,
    id: &str,
    content: &FileContent,
    size: u64,
) -> Result<Vec<Part>> {
    let mut running = JoinSet::new();
    let mut parts = Vec::new();
    for (start, number) in (0..size).step_by(PART as usize).zip(1..) {
        if running.len() == AT_ONCE
            && let Some(part) = running.join_next().await
        {
            parts.push(part??);
        }
        let payload = part(content, start, PART.min(size - start));
        let (bucket, id, key) = (bucket.clone(), id.to_owned(), key.to_owned());
        running.spawn(async move {
            let call = Call::new(Method::PUT, &key)
                .query("partNumber", number.to_string())
                .query("uploadId", id)
                .payload(payload);
            let answer = bucket.call(call).await?;
            let etag = answer.header("etag").unwrap_or_default().into();
            Ok::<_, cargohold_contracts::Error>(Part { etag, number })
        });
    }
    while let Some(part) = running.join_next().await {
        parts.push(part??);
    }
    parts.sort_by_key(|part| part.number);
    Ok(parts)
}

pub struct Part {
    pub etag: String,
    pub number: u64,
}

pub async fn create_parts(
    bucket: &Bucket,
    key: &str,
    headers: Vec<(&str, String)>,
) -> Result<String> {
    let mut call = Call::new(Method::POST, key).query("uploads", "");
    call.headers = headers;
    let answer = bucket.call(call).await?;
    let id = xml::text(answer.text(), "UploadId").filter(|id| !id.is_empty());
    id.ok_or_else(|| cargohold_contracts::Error::internal("S3 did not name the upload"))
}

pub async fn complete_parts(
    bucket: &Bucket,
    key: &str,
    id: &str,
    parts: &[Part],
    must_be_new: bool,
) -> Result<crate::answer::Answer> {
    let parts: String = parts
        .iter()
        .map(|Part { etag, number }| {
            let etag = escape(etag);
            format!("<Part><PartNumber>{number}</PartNumber><ETag>{etag}</ETag></Part>")
        })
        .collect();
    let namespace = "http://s3.amazonaws.com/doc/2006-03-01/";
    let body =
        format!("<CompleteMultipartUpload xmlns=\"{namespace}\">{parts}</CompleteMultipartUpload>");
    let mut call = Call::new(Method::POST, key)
        .header(CONTENT_TYPE.as_str(), "application/xml")
        .query("uploadId", id)
        .payload(body);
    if must_be_new {
        call = call.header("if-none-match", "*");
    }
    bucket.call(call).await
}

pub async fn abort_parts(bucket: &Bucket, key: &str, id: &str) {
    let call = Call::new(Method::DELETE, key).query("uploadId", id);
    if let Err(cause) = bucket.call(call).await {
        let bucket = bucket.name();
        error!("Failed to abort the S3 upload {id} at {bucket}/{key}: {cause:?}");
    }
}
