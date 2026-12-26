use std::sync::Arc;

use cargohold_contracts::{Error, Result};
use http::{HeaderMap, Method};
use tracing::error;

use super::container::{Call, Container, length_in, piece_for};
use crate::{answer::header, canonical::encode_query, content::in_pieces, xml};

const KEPT: [(&str, &str); 5] = [
    ("cache-control", "x-ms-blob-cache-control"),
    ("content-disposition", "x-ms-blob-content-disposition"),
    ("content-encoding", "x-ms-blob-content-encoding"),
    ("content-language", "x-ms-blob-content-language"),
    ("content-type", "x-ms-blob-content-type"),
];

fn kept(source: &HeaderMap) -> Result<Vec<(&str, String)>> {
    let mut headers = vec![("if-none-match", "*".to_owned())];
    for (from, to) in KEPT {
        headers.extend(header(source, from).map(|value| (to, value.into())));
    }
    for (name, value) in source {
        if name.as_str().starts_with("x-ms-meta-") {
            headers.push((name.as_str(), value.to_str()?.into()));
        }
    }
    Ok(headers)
}

async fn tags_of(container: &Container, key: &str) -> Result<String> {
    let call = Call::new(Method::GET, key).query("comp", "tags");
    let answer = container.call(call).await?;
    let tags = xml::all(answer.text(), "Tag").into_iter();
    Ok(encode_query(tags.filter_map(|tag| {
        let part = |name| xml::text(tag, name).map(Into::into);
        Some((part("Key")?, part("Value")?))
    })))
}

pub async fn copy(container: &Arc<Container>, from: &str, to: &str) -> Result<()> {
    if from == to {
        return Err(Error::internal(
            "Storage copy requires different source and destination keys",
        ));
    }
    let missing = || Error::internal(format!("Azure storage source is not readable: {from}"));
    let source = container.head(from).await?.ok_or_else(missing)?;
    let size = length_in(&source).ok_or_else(missing)?;
    let etag = header(&source, "etag").map(str::to_owned);
    let mut headers = kept(&source)?;
    let tags = tags_of(container, from).await?;
    if !tags.is_empty() {
        headers.push(("x-ms-tags", tags));
    }
    let blocks = in_pieces(size, piece_for(size), |piece| {
        let (container, etag) = (container.clone(), etag.clone());
        let (from, to) = (from.to_owned(), to.to_owned());
        async move {
            let range = piece.start..=piece.start + piece.length - 1;
            let found = container.get(&from, Some(range), etag.as_deref()).await?;
            let missing = || Error::internal(format!("{from} is gone"));
            let body = found.ok_or_else(missing)?.into_body();
            let data = body.collect(piece.length as usize).await?;
            container.store_block(&to, piece, data.into()).await
        }
    });
    let copied = container.join_blocks(to, &blocks.await?, headers).await?;
    let checked = container.head(to).await;
    if matches!(&checked, Ok(Some(head)) if length_in(head) == Some(size)) {
        return Ok(());
    }
    let removed = match copied.header("etag") {
        Some(etag) => container.delete(to, Some(etag)).await,
        None => Err(Error::internal(
            "Azure copy did not return an ETag for safe cleanup",
        )),
    };
    if let Err(cause) = removed {
        let name = &container.name;
        error!("Failed to remove unsuccessful Azure copy at {name}/{to}: {cause:?}");
    }
    checked?;
    Err(Error::internal(format!(
        "Copied Azure object is not readable at its expected length: {to}"
    )))
}
