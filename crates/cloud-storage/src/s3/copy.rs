use cargohold_contracts::{Error, Result};
use http::{HeaderMap, Method};
use tracing::error;

use super::{
    Acl,
    bucket::{Bucket, Call, size_of},
    upload::{Part, abort_parts, acl, complete_parts, create_parts},
};
use crate::{
    answer::{Answer, header},
    canonical::{encode, encode_path, encode_query},
    xml,
};

const LIMIT: u64 = 5 * 1024 * 1024 * 1024;
const PART: u64 = 256 * 1024 * 1024;
const ENCRYPTION: [&str; 2] = [
    "x-amz-server-side-encryption",
    "x-amz-server-side-encryption-aws-kms-key-id",
];
const KEPT: [&str; 7] = [
    "cache-control",
    "content-disposition",
    "content-encoding",
    "content-language",
    "content-type",
    "expires",
    "x-amz-storage-class",
];

struct Copied {
    etag: Option<String>,
    version: Option<String>,
}

impl Copied {
    fn of(answer: &Answer) -> Self {
        Self {
            etag: xml::text(answer.text(), "ETag"),
            version: answer.header("x-amz-version-id").map(Into::into),
        }
    }
}

struct Source<'a> {
    address: String,
    head: HeaderMap,
    key: &'a str,
    size: u64,
}

impl Source<'_> {
    fn copied<'a>(&self, names: &[&'a str]) -> Vec<(&'a str, String)> {
        let headers = names.iter().filter_map(|name| {
            let value = header(&self.head, *name)?;
            Some((*name, value.to_owned()))
        });
        headers.collect()
    }

    fn call<'a>(&self, method: Method, to: &'a str) -> Call<'a> {
        let call = Call::new(method, to).header("x-amz-copy-source", self.address.as_str());
        match header(&self.head, "etag") {
            Some(etag) => call.header("x-amz-copy-source-if-match", etag),
            None => call,
        }
    }
}

async fn find<'a>(bucket: &Bucket, key: &'a str) -> Result<Source<'a>> {
    let head = bucket.head(key).await?;
    let head = head.ok_or_else(|| Error::internal(format!("{key} is missing in S3")))?;
    let size = size_of(&head);
    Ok(Source {
        address: format!("{}/{}", encode(bucket.name()), encode_path(key)),
        head,
        key,
        size: size.ok_or_else(|| Error::internal("Storage source has no known length"))?,
    })
}

#[cfg(test)]
pub async fn copy_all_parts(bucket: &Bucket, from: &str, to: &str) -> Result<()> {
    let source = find(bucket, from).await?;
    copy_in_parts(bucket, &source, to, None).await.map(drop)
}

pub async fn copy(bucket: &Bucket, from: &str, to: &str, own_acl: Option<Acl>) -> Result<()> {
    if from == to {
        return Err(Error::internal(
            "Storage copy requires different source and destination keys",
        ));
    }
    let source = find(bucket, from).await?;
    let copied = match source.size <= LIMIT {
        true => copy_at_once(bucket, &source, to, own_acl).await?,
        false => copy_in_parts(bucket, &source, to, own_acl).await?,
    };
    let checked = bucket.head(to).await;
    if matches!(&checked, Ok(Some(head)) if size_of(head) == Some(source.size)) {
        return Ok(());
    }
    remove(bucket, to, copied).await;
    checked?;
    Err(Error::internal(format!(
        "Copied storage object is not readable at its expected length: {to}"
    )))
}

async fn copy_at_once(
    bucket: &Bucket,
    source: &Source<'_>,
    to: &str,
    own_acl: Option<Acl>,
) -> Result<Copied> {
    let mut call = source
        .call(Method::PUT, to)
        .header("if-none-match", "*")
        .header("x-amz-metadata-directive", "COPY")
        .header("x-amz-tagging-directive", "COPY");
    call.headers.extend(source.copied(&ENCRYPTION));
    call.headers.extend(acl(own_acl));
    Ok(Copied::of(&bucket.call(call).await?))
}

async fn copy_in_parts(
    bucket: &Bucket,
    source: &Source<'_>,
    to: &str,
    own_acl: Option<Acl>,
) -> Result<Copied> {
    let tags = Call::new(Method::GET, source.key).query("tagging", "");
    let tags = bucket.call(tags).await?;
    let tags = xml::all(tags.text(), "Tag").into_iter().filter_map(|tag| {
        Some((
            xml::text(tag, "Key")?.into(),
            xml::text(tag, "Value")?.into(),
        ))
    });
    let tags = encode_query(tags);

    let mut headers = source.copied(&KEPT);
    headers.extend(source.copied(&ENCRYPTION));
    headers.extend(acl(own_acl));
    if !tags.is_empty() {
        headers.push(("x-amz-tagging", tags));
    }
    let metadata = source.head.iter();
    let metadata = metadata.filter(|(name, _)| name.as_str().starts_with("x-amz-meta-"));
    for (name, value) in metadata {
        headers.push((name.as_str(), value.to_str()?.into()));
    }
    let id = create_parts(bucket, to, headers).await?;
    let copied = copy_parts(bucket, source, to, &id).await;
    if copied.is_err() {
        abort_parts(bucket, to, &id).await;
    }
    copied
}

async fn copy_parts(bucket: &Bucket, source: &Source<'_>, to: &str, id: &str) -> Result<Copied> {
    let mut parts = Vec::new();
    for (start, number) in (0..source.size).step_by(PART as usize).zip(1..) {
        let end = (start + PART).min(source.size) - 1;
        let call = source
            .call(Method::PUT, to)
            .header("x-amz-copy-source-range", format!("bytes={start}-{end}"))
            .query("partNumber", number.to_string())
            .query("uploadId", id);
        let answer = bucket.call(call).await?;
        let etag = xml::text(answer.text(), "ETag");
        let etag = etag.ok_or_else(|| {
            Error::internal(format!("S3 copy part {number} did not return an ETag"))
        })?;
        parts.push(Part { etag, number });
    }
    Ok(Copied::of(
        &complete_parts(bucket, to, id, &parts, true).await?,
    ))
}

async fn remove(bucket: &Bucket, key: &str, copied: Copied) {
    let version = copied.version.filter(|version| version != "null");
    let mut call = Call::new(Method::DELETE, key);
    let removed = match (copied.etag, version) {
        (None, None) => Err(Error::internal(
            "S3 copy did not return an ETag or version for safe cleanup",
        )),
        (etag, version) => {
            if let Some(etag) = etag {
                call = call.header("if-match", etag);
            }
            if let Some(version) = version {
                call = call.query("versionId", version);
            }
            bucket.call(call).await
        }
    };
    if let Err(cause) = removed {
        let bucket = bucket.name();
        error!("Failed to remove unsuccessful S3 copy at {bucket}/{key}: {cause:?}");
    }
}
