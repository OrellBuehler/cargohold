use std::{
    fs, io,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, ready},
};

use bytes::Bytes;
use cargohold_contracts::{
    AccessArgs, Body, Document, DocumentExt, Endpoint, Error, FindVersionById, Id, Req, Response,
    Result, SanitizedCollection, Upload, UploadHandlerArgs, Value, Where, db, document,
    execute_access, field, json, json_response,
};
use cargohold_query::{append_version, resolve_virtual_fields};
use futures_core::Stream;
use http::{
    HeaderMap, HeaderValue, StatusCode,
    header::{
        ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_SECURITY_POLICY, CONTENT_TYPE, RANGE,
    },
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, ReadBuf, Take};
use tracing::error;

use crate::{
    cleanup::db_context,
    content::{Content, blocking},
    detect::detect,
    local::path_in,
    names::{extension, is_xml_type, type_of_extension},
    paste::paste_url,
    stored::{Role, Status, entry_at, requested, status, with_original},
};

const CHUNK: usize = 64 * 1024;
const POLICY: &str = "script-src 'none'; frame-src 'none'; object-src 'none'";

pub fn endpoints() -> Vec<Endpoint> {
    vec![
        Endpoint::get("/file/:filename", get_file),
        Endpoint::get("/paste-url/:id?", paste_url),
    ]
}

struct Request {
    req: Req,
    collection: Arc<SanitizedCollection>,
    filename: String,
    prefix: Option<String>,
    is_original: bool,
}

async fn get_file(req: Req) -> Result<Response> {
    let slug = req.route_params.text("collection").unwrap_or_default();
    let collection = req.cms.collection(slug)?.clone();
    let Some(upload) = collection.upload.get() else {
        return Err(Error::api(
            format!("This collection is not an upload collection: {slug}"),
            StatusCode::BAD_REQUEST,
        ));
    };
    let request = Request {
        filename: req.route_params.text("filename").unwrap_or_default().into(),
        prefix: req.query.text("prefix").map(Into::into),
        is_original: req.query.text("original") == Some("true"),
        collection: collection.clone(),
        req: req.clone(),
    };
    let version = req.query.text("version").filter(|id| !id.is_empty());
    let has_versions = collection.versions.is_enabled();
    if let Some(version) = version.filter(|_| has_versions) {
        let doc = request.file_of_version(version).await?;
        return request.respond(upload, doc).await;
    }
    let mut doc = request.check_access(None).await?;
    if doc.is_none() && has_versions {
        let found = request.find(None).await?;
        doc = Some(found.ok_or_else(|| Error::not_found(&req.i18n))?);
    }
    request.respond(upload, doc.unwrap_or_default()).await
}

impl Request {
    async fn check_access(&self, id: Option<&Id>) -> Result<Option<Document>> {
        let Self {
            req, collection, ..
        } = self;
        if leaves_folder(&self.filename) {
            return Err(Error::forbidden(&req.i18n));
        }
        let args = AccessArgs {
            id: id.cloned(),
            data: Some(document! { "filename": self.filename.as_str() }.into()),
            is_reading_static_file: true,
            ..AccessArgs::new(req, &collection.slug)
        };
        let access = execute_access(collection.access.read.as_ref(), args, false).await?;
        let fields = &collection.flattened_fields;
        let access = access
            .filter()
            .map(|filter| resolve_virtual_fields(&req.cms.config, fields, filter));
        let found = match id {
            Some(id) => {
                let filter = field("id").equals(id.clone());
                let find = db::FindOne {
                    filter: filter.and(access.unwrap_or_default()),
                    locale: req.locale.as_ref().map(|locale| locale.as_str().into()),
                    ..db::FindOne::new(collection.slug.as_str())
                };
                req.cms.db.find_one(&db_context(req), find).await?
            }
            None if access.is_none() && self.prefix.is_none() => return Ok(None),
            None => self.find(access).await?,
        };
        found.map(Some).ok_or_else(|| Error::forbidden(&req.i18n))
    }

    async fn find(&self, access: Option<Where>) -> Result<Option<Document>> {
        let Self {
            req, collection, ..
        } = self;
        if leaves_folder(&self.filename) {
            return Err(Error::forbidden(&req.i18n));
        }
        let mut filter = with_filename(collection, &self.filename);
        if let Some(prefix) = &self.prefix {
            filter = filter.and(field("prefix").equals(prefix.as_str()));
        }
        let filter = filter.and(access.unwrap_or_default());
        let slug = collection.slug.as_str();
        let (db, ctx) = (&req.cms.db, &db_context(req));
        let find = db::FindOne {
            filter: filter.clone(),
            ..db::FindOne::new(slug)
        };
        let found = db.find_one(ctx, find).await?;
        if found.is_some() || !cargohold_versions::has_drafts(collection) {
            return Ok(found);
        }
        let find = db::Find::new(slug).filter(append_version(filter)).limit(1);
        let drafts = db.query_drafts(ctx, find).await?;
        Ok(drafts.docs.into_iter().next())
    }

    async fn file_of_version(&self, id: &str) -> Result<Document> {
        let Self {
            req, collection, ..
        } = self;
        let slug = collection.slug.as_str();
        let find = db::Find::new(slug).filter(field("id").equals(id)).limit(1);
        let found = req.cms.db.find_versions(&db_context(req), find).await?;
        let mut row = found.docs.into_iter().next().unwrap_or_default();
        let parent = row.get("parent").and_then(Id::from_value);
        let version = match row.shift_remove("version") {
            Some(Value::Object(version)) => self.version_with_file(version),
            _ => Ok(None),
        };
        self.check_access(parent.as_ref()).await?;
        let find = FindVersionById {
            depth: Some(0),
            override_access: false,
            show_hidden_fields: true,
            ..FindVersionById::new(slug, id)
        };
        let versions = &req.cms.operations.versions;
        versions.find_version_by_id(req.clone(), find).await?;
        let mut version = version?.ok_or_else(|| Error::not_found(&req.i18n))?;
        version.extend(parent.map(|id| ("id".into(), id.into())));
        Ok(version)
    }

    fn version_with_file(&self, version: Document) -> Result<Option<Document>> {
        let Self {
            req, collection, ..
        } = self;
        let api = &req.cms.config.routes.api;
        let doc = with_original(api, collection, version);
        let Some((role, entry)) = requested(&doc, &self.filename, self.is_original) else {
            return Ok(None);
        };
        if let Some(prefix) = &self.prefix
            && entry.text("prefix").unwrap_or_default() != prefix
        {
            return Ok(None);
        }
        let status_of = |role: &Role, entry| status(api, collection, &doc, role, entry, false);
        match status_of(&role, entry)? {
            Some(Status::Stored(_)) => Ok(Some(doc)),
            Some(Status::BuiltOnRequest) => {
                let original = entry_at(&doc, &Role::Original);
                let original = original.map(|entry| status_of(&Role::Original, entry));
                match original.transpose()?.flatten() {
                    Some(Status::Stored(_)) => {
                        Err(Error::not_implemented("building files on request"))
                    }
                    _ => Ok(None),
                }
            }
            _ => Ok(None),
        }
    }

    async fn respond(&self, upload: &Upload, doc: Document) -> Result<Response> {
        for handler in &upload.handlers {
            let args = UploadHandlerArgs {
                req: self.req.clone(),
                doc: doc.clone(),
                collection: self.collection.slug.clone(),
                filename: self.filename.clone(),
                prefix: self.prefix.clone(),
                is_original: self.is_original,
                transform: false,
                upload_reference: None,
            };
            if let Some(response) = handler.call(args).await? {
                return Ok(response);
            }
        }
        let directory = upload.static_dir.as_deref().filter(|path| !path.is_empty());
        let directory = std::path::absolute(directory.unwrap_or(&self.collection.slug))?;
        let path = path_in(&directory, &self.filename)?;
        let Some((mime_type, size)) = describe(path.clone()).await? else {
            error!(
                "File {} for collection {} is missing on the disk. Expected path: {}",
                self.filename,
                self.collection.slug,
                path.display()
            );
            return json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "errors": [{ "message": "Something went wrong." }] }),
            );
        };

        let header = self.req.headers.get(RANGE);
        let range = match header.filter(|header| !header.is_empty()) {
            None => None,
            Some(header) => match parse_range(size, header.to_str().unwrap_or_default()) {
                Some(range) => Some(range),
                None => {
                    let mut response = Response::default();
                    *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
                    let unsatisfied = HeaderValue::try_from(format!("bytes */{size}"))?;
                    let headers = HeaderMap::from_iter([(CONTENT_RANGE, unsatisfied)]);
                    *response.headers_mut() = change_headers(upload, headers);
                    return Ok(response);
                }
            },
        };
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(mime_type));
        headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        if is_xml_type(mime_type) {
            headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(POLICY));
        }
        let mut status = StatusCode::OK;
        let (mut start, mut length) = (0, size);
        if let Some(range) = range {
            status = StatusCode::PARTIAL_CONTENT;
            (start, length) = (*range.start(), range.end() - range.start() + 1);
            let range = format!("bytes {}-{}/{size}", range.start(), range.end());
            headers.insert(CONTENT_RANGE, range.try_into()?);
        }
        headers.insert(CONTENT_LENGTH, length.into());
        let mut response = Response::new(read_file(&path, start, length).await?);
        *response.status_mut() = status;
        *response.headers_mut() = change_headers(upload, headers);
        Ok(response)
    }
}

fn change_headers(upload: &Upload, headers: HeaderMap) -> HeaderMap {
    match &upload.modify_response_headers {
        Some(change) => change.call(headers),
        None => headers,
    }
}

fn leaves_folder(filename: &str) -> bool {
    filename.contains("../") || filename.contains("..\\")
}

pub fn with_filename(collection: &SanitizedCollection, filename: &str) -> Where {
    let variants = collection
        .upload
        .get()
        .map_or(&[][..], |upload| &upload.variants);
    let variants = variants
        .iter()
        .map(|variant| format!("variants.{}.filename", variant.name));
    let paths = ["filename".to_owned(), "original.filename".into()].into_iter();
    Where::any_of(
        paths
            .chain(variants)
            .map(|path| field(path).equals(filename)),
    )
}

async fn describe(path: PathBuf) -> Result<Option<(&'static str, u64)>> {
    blocking(move || {
        match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => {}
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => return Ok(None),
        }
        let content = Content::open(&path)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mime_type = match detect(&content)? {
            Some(file_type) => file_type.mime_type,
            None => type_of_extension(&name)?,
        };
        let is_svg = mime_type == "application/xml" && extension(&name).eq_ignore_ascii_case("svg");
        let mime_type = if is_svg { "image/svg+xml" } else { mime_type };
        Ok(Some((mime_type, content.size())))
    })
    .await
}

fn leading_number(text: &str) -> Option<i64> {
    let text = text.trim_start();
    let end = text.find(|char: char| !char.is_ascii_digit());
    text[..end.unwrap_or(text.len())].parse().ok()
}

fn parse_range(size: u64, header: &str) -> Option<RangeInclusive<u64>> {
    let last = i64::try_from(size).ok()? - 1;
    let ranges = header.strip_prefix("bytes=")?;
    ranges.split(',').find_map(|range| {
        let mut bounds = range.split('-').map(leading_number);
        let (start, end) = match (bounds.next()?, bounds.next().flatten()) {
            (None, end) => (last + 1 - end?, last),
            (Some(start), end) => (start, end.unwrap_or(last).min(last)),
        };
        let start = u64::try_from(start).ok()?;
        let end = u64::try_from(end).ok()?;
        (start <= end).then_some(start..=end)
    })
}

struct FileStream {
    file: Take<tokio::fs::File>,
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
        Poll::Ready(Some(if buffer.filled().is_empty() {
            Err(io::Error::from(io::ErrorKind::UnexpectedEof).into())
        } else {
            Ok(Bytes::copy_from_slice(buffer.filled()))
        }))
    }
}

async fn read_file(path: &Path, start: u64, length: u64) -> Result<Body> {
    let mut file = tokio::fs::File::open(path).await?;
    file.seek(io::SeekFrom::Start(start)).await?;
    Ok(Body::Stream(Box::pin(FileStream {
        file: file.take(length),
        chunk: vec![0; CHUNK].into(),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_read_like_in_payload() {
        for (header, range) in [
            ("bytes=0-99", Some(0..=99)),
            ("bytes=100-", Some(100..=999)),
            ("bytes=-100", Some(900..=999)),
            ("bytes=0-0", Some(0..=0)),
            ("bytes=900-5000", Some(900..=999)),
            ("bytes=5000-6000, 1-2", Some(1..=2)),
            ("bytes=1000-", None),
            ("bytes=-2000", None),
            ("bytes=5-1", None),
            ("bytes=a-b", None),
            ("items=0-1", None),
            ("bytes", None),
        ] {
            assert_eq!(parse_range(1000, header), range, "{header}");
        }
        assert_eq!(parse_range(0, "bytes=0-"), None);
    }
}
