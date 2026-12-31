use std::{
    fs::Metadata,
    io::{self, SeekFrom},
    path::{Component, Path, PathBuf},
    pin::Pin,
    task::{Context, Poll, ready},
    time::UNIX_EPOCH,
};

use bytes::Bytes;
use cargohold_contracts::{Body, Req, Response, Result};
use futures_core::Stream;
use http::{
    HeaderValue, Method, StatusCode,
    header::{
        ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG, HeaderMap,
        IF_NONE_MATCH, IF_RANGE, RANGE,
    },
};
use tokio::{
    fs::File,
    io::{AsyncRead, AsyncReadExt, AsyncSeekExt, ReadBuf, Take},
};

use crate::query::try_decode;

const FOLDER: &str = "public";
const CHUNK: usize = 64 * 1024;

const TYPES: [(&str, &str); 32] = [
    ("avif", "image/avif"),
    ("css", "text/css; charset=UTF-8"),
    ("csv", "text/csv; charset=UTF-8"),
    ("gif", "image/gif"),
    ("htm", "text/html; charset=UTF-8"),
    ("html", "text/html; charset=UTF-8"),
    ("ico", "image/x-icon"),
    ("jpeg", "image/jpeg"),
    ("jpg", "image/jpeg"),
    ("js", "application/javascript; charset=UTF-8"),
    ("json", "application/json; charset=UTF-8"),
    ("map", "application/json; charset=UTF-8"),
    ("md", "text/markdown; charset=UTF-8"),
    ("mjs", "application/javascript; charset=UTF-8"),
    ("mp3", "audio/mpeg"),
    ("mp4", "video/mp4"),
    ("otf", "font/otf"),
    ("pdf", "application/pdf"),
    ("png", "image/png"),
    ("svg", "image/svg+xml"),
    ("ttf", "font/ttf"),
    ("txt", "text/plain; charset=UTF-8"),
    ("vtt", "text/vtt; charset=UTF-8"),
    ("wasm", "application/wasm"),
    ("wav", "audio/wav"),
    ("webm", "video/webm"),
    ("webmanifest", "application/manifest+json; charset=UTF-8"),
    ("webp", "image/webp"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    ("xml", "application/xml"),
    ("zip", "application/zip"),
];

pub(crate) async fn respond(req: &Req, path: &str) -> Result<Option<Response>> {
    if ![Method::GET, Method::HEAD].contains(&req.method) {
        return Ok(None);
    }
    let Some(path) = path_in(Path::new(FOLDER), path) else {
        return Ok(None);
    };
    match tokio::fs::metadata(&path).await {
        Ok(metadata) if metadata.is_file() => send(&req.headers, &path, &metadata).await.map(Some),
        _ => Ok(None),
    }
}

fn path_in(folder: &Path, path: &str) -> Option<PathBuf> {
    let mut file = folder.to_path_buf();
    for part in path.strip_prefix('/')?.split('/') {
        let name = try_decode(part)?;
        let mut components = Path::new(&name).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(own)), None) if own == name.as_str() => file.push(own),
            _ => return None,
        }
    }
    Some(file)
}

async fn send(asked: &HeaderMap, path: &Path, metadata: &Metadata) -> Result<Response> {
    let size = metadata.len();
    let changed = metadata.modified()?.duration_since(UNIX_EPOCH);
    let changed = changed.map_or(0, |time| time.as_millis());
    let tag = format!("W/\"{size:x}-{changed:x}\"");
    let text = |name| asked.get(name).and_then(|value| value.to_str().ok());
    let mut response = Response::default();
    let headers = response.headers_mut();
    headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("public, max-age=0"));
    headers.insert(ETAG, tag.as_str().try_into()?);
    let known = text(IF_NONE_MATCH).unwrap_or_default();
    if known
        .split(',')
        .any(|own| [&tag, "*"].contains(&own.trim()))
    {
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        return Ok(response);
    }
    let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
    let mimetype = TYPES.iter().find(|(known, _)| ending == *known);
    let mimetype = mimetype.map_or("application/octet-stream", |(_, mimetype)| mimetype);
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(mimetype));
    let range = text(RANGE).filter(|_| !asked.contains_key(IF_RANGE));
    let (start, length) = match range.and_then(|range| bounds(range, size)) {
        Some((start, end)) if start <= end => {
            headers.insert(
                CONTENT_RANGE,
                format!("bytes {start}-{end}/{size}").try_into()?,
            );
            (start, end - start + 1)
        }
        Some(_) => {
            headers.insert(CONTENT_RANGE, format!("bytes */{size}").try_into()?);
            *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
            return Ok(response);
        }
        None => (0, size),
    };
    headers.insert(CONTENT_LENGTH, length.into());
    if headers.contains_key(CONTENT_RANGE) {
        *response.status_mut() = StatusCode::PARTIAL_CONTENT;
    }
    let mut file = File::open(path).await?;
    file.seek(SeekFrom::Start(start)).await?;
    *response.body_mut() = Body::Stream(Box::pin(FileStream {
        file: file.take(length),
        chunk: vec![0; CHUNK].into(),
    }));
    Ok(response)
}

fn bounds(range: &str, size: u64) -> Option<(u64, u64)> {
    let last = size.checked_sub(1)?;
    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
    let (start, end) = (start.trim(), end.trim());
    Some(match (start, end) {
        ("", _) => (size.saturating_sub(end.parse().ok()?), last),
        (_, "") => (start.parse().ok()?, last),
        _ => (start.parse().ok()?, last.min(end.parse().ok()?)),
    })
}

struct FileStream {
    file: Take<File>,
    chunk: Box<[u8]>,
}

impl Stream for FileStream {
    type Item = Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.file.limit() == 0 {
            return Poll::Ready(None);
        }
        let Self { file, chunk } = &mut *self;
        let mut buffer = ReadBuf::new(chunk);
        ready!(Pin::new(file).poll_read(context, &mut buffer))?;
        Poll::Ready(Some(match buffer.filled() {
            [] => Err(io::Error::from(io::ErrorKind::UnexpectedEof).into()),
            filled => Ok(Bytes::copy_from_slice(filled)),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_of_the_folder_are_found() {
        let path = |path| path_in(Path::new("public"), path);
        assert_eq!(path("/logo.svg"), Some("public/logo.svg".into()));
        assert_eq!(path("/a%20b/%C3%A4.png"), Some("public/a b/ä.png".into()));
        assert_eq!(path("/.well-known/a"), Some("public/.well-known/a".into()));
        for wrong in [
            "",
            "/",
            "/a/",
            "//etc/passwd",
            "/../.env",
            "/a/../../.env",
            "/%2e%2e/.env",
            "/..%2f.env",
            "/a%2fb",
            "/.",
            "/%zz",
            "/%ff",
        ] {
            assert_eq!(path(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_part_of_a_file_is_asked_for() {
        assert_eq!(bounds("bytes=0-3", 10), Some((0, 3)));
        assert_eq!(bounds("bytes=4-", 10), Some((4, 9)));
        assert_eq!(bounds("bytes=-3", 10), Some((7, 9)));
        assert_eq!(bounds("bytes=8-90", 10), Some((8, 9)));
        assert_eq!(bounds("bytes=0-1,3-4", 10), None);
        assert_eq!(bounds("lines=0-1", 10), None);
        assert_eq!(bounds("bytes=0-1", 0), None);
    }
}
