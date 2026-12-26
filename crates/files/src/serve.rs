use std::{fs, io, ops::RangeInclusive, path::PathBuf, sync::Arc};

use cargohold_contracts::{
    AccessArgs, Body, Document, DocumentExt, Endpoint, Error, FileRole, FindVersionById, Id, Req,
    Response, Result, SanitizedCollection, Upload, UploadHandlerArgs, Value, Where, db, document,
    execute_access, field, json, json_response,
};
use cargohold_query::{append_version, resolve_virtual_fields};
use cargohold_versions::{check_file_access, has_drafts};
use http::{
    HeaderMap, HeaderValue, StatusCode,
    header::{
        ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_SECURITY_POLICY, CONTENT_TYPE, RANGE,
    },
};
use tracing::error;

use crate::{
    cleanup::db_context,
    content::{Content, blocking},
    detect::detect,
    local::path_in,
    names::{extension, is_xml_type, type_of_extension},
    paste::paste_url,
    source::read_file,
    stored::{Status, api_path, entry_at, is_built_on_request, requested, status, stored_doc},
};

pub const POLICY: &str = "script-src 'none'; frame-src 'none'; object-src 'none'";

pub fn endpoints() -> Vec<Endpoint> {
    vec![
        Endpoint::get("/paste-url/:id?", paste_url),
        Endpoint::get("/file/:filename", get_file),
    ]
}

#[derive(Clone)]
pub struct Request {
    pub req: Req,
    pub collection: Arc<SanitizedCollection>,
    pub filename: String,
    pub prefix: Option<String>,
    pub is_original: bool,
}

#[derive(Clone, Copy)]
pub struct Served<'a> {
    pub doc: Option<&'a Document>,
    pub filename: &'a str,
    pub is_original: bool,
    pub is_source: bool,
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
        let found = requested(&doc, &request.filename, request.is_original);
        if found.is_some_and(|(_, entry)| is_built_on_request(entry)) {
            return request.build(upload, Some(doc)).await;
        }
        return request.respond(upload, request.served(Some(&doc))).await;
    }
    if !req.cms.config.upload.transformers.is_empty() {
        return request.build(upload, None).await;
    }
    let mut doc = request.check_access(None).await?;
    if doc.is_none() && has_versions {
        let found = request.find(None).await?;
        doc = Some(found.ok_or_else(|| Error::not_found(&req.i18n))?);
    }
    request.respond(upload, request.served(doc.as_ref())).await
}

impl Request {
    pub fn served<'a>(&'a self, doc: Option<&'a Document>) -> Served<'a> {
        Served {
            doc,
            filename: &self.filename,
            is_original: self.is_original,
            is_source: false,
        }
    }

    pub async fn check_access(&self, id: Option<Id>) -> Result<Option<Document>> {
        let Self {
            req, collection, ..
        } = self;
        if id.is_some() {
            return check_file_access(req, collection, id, &self.filename).await;
        }
        if leaves_folder(&self.filename) {
            return Err(Error::forbidden(&req.i18n));
        }
        let args = AccessArgs {
            data: Some(document! { "filename": self.filename.as_str() }.into()),
            is_reading_static_file: true,
            ..AccessArgs::new(req, &collection.slug)
        };
        let access = execute_access(collection.access.read.as_ref(), args, false).await?;
        let fields = &collection.flattened_fields;
        let access = access
            .filter()
            .map(|filter| resolve_virtual_fields(&req.cms.config, fields, filter));
        if access.is_none() && self.prefix.is_none() {
            return Ok(None);
        }
        let found = self.find(access).await?;
        found.map(Some).ok_or_else(|| Error::forbidden(&req.i18n))
    }

    pub async fn find(&self, access: Option<Where>) -> Result<Option<Document>> {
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
        if found.is_some() || !has_drafts(collection) {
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
            Some(Value::Object(version)) => self.version_with_file(version).await,
            _ => Ok(None),
        };
        self.check_access(parent.clone()).await?;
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

    async fn version_with_file(&self, version: Document) -> Result<Option<Document>> {
        let Self {
            req, collection, ..
        } = self;
        let api = &api_path(&req.cms.config);
        let doc = stored_doc(req, collection, version).await?;
        let Some((role, entry)) = requested(&doc, &self.filename, self.is_original) else {
            return Ok(None);
        };
        if let Some(prefix) = &self.prefix
            && entry.text("prefix").unwrap_or_default() != prefix
        {
            return Ok(None);
        }
        let status_of = |role: &FileRole, entry| status(api, collection, &doc, role, entry, false);
        match status_of(&role, entry)? {
            Some(Status::Stored(_)) => Ok(Some(doc)),
            Some(Status::BuiltOnRequest) => {
                let original = entry_at(&doc, &FileRole::Original);
                let original = original.map(|entry| status_of(&FileRole::Original, entry));
                let original = original.transpose()?.flatten();
                let is_stored = matches!(original, Some(Status::Stored(_)));
                Ok(is_stored.then_some(doc))
            }
            _ => Ok(None),
        }
    }

    pub async fn respond(&self, upload: &Upload, served: Served<'_>) -> Result<Response> {
        let Served {
            doc,
            filename,
            is_original,
            is_source,
        } = served;
        for handler in &upload.handlers {
            let args = UploadHandlerArgs {
                req: self.req.clone(),
                doc: doc.cloned(),
                collection: self.collection.slug.clone(),
                filename: filename.into(),
                prefix: self.prefix.clone(),
                is_original,
                transform: is_source,
                upload_reference: None,
            };
            if let Some(response) = handler.call(args).await? {
                return Ok(response);
            }
        }
        let directory = upload.static_dir.as_deref().filter(|path| !path.is_empty());
        let directory = std::path::absolute(directory.unwrap_or(&self.collection.slug))?;
        let path = path_in(&directory, filename)?;
        let Some((mime_type, size)) = describe(path.clone()).await? else {
            error!(
                "File {filename} for collection {} is missing on the disk. Expected path: {}",
                self.collection.slug,
                path.display()
            );
            return json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "errors": [{ "message": "Something went wrong." }] }),
            );
        };

        let Answer {
            mut headers,
            range,
            status,
        } = Answer::to(&self.req, size, is_source)?;
        let mut body = Body::Empty;
        if status != StatusCode::RANGE_NOT_SATISFIABLE {
            headers.insert(CONTENT_TYPE, HeaderValue::from_static(mime_type));
            restrict_xml(mime_type, &mut headers);
            let start = range.as_ref().map_or(0, |range| *range.start());
            let length = range.map_or(size, |range| range.end() - range.start() + 1);
            body = Body::Stream(read_file(&path, start, length).await?);
        }
        let mut response = Response::new(body);
        *response.status_mut() = status;
        *response.headers_mut() = match is_source {
            true => headers,
            false => change_headers(upload, headers),
        };
        Ok(response)
    }
}

pub struct Answer {
    pub headers: HeaderMap,
    pub range: Option<RangeInclusive<u64>>,
    pub status: StatusCode,
}

impl Answer {
    pub fn to(req: &Req, size: u64, is_source: bool) -> Result<Self> {
        let header = req.headers.get(RANGE).filter(|_| !is_source);
        let header = header.filter(|header| !header.is_empty());
        let range = header.map(|header| parse_range(size, header.to_str().unwrap_or_default()));
        let mut headers = HeaderMap::new();
        if let Some(None) = range {
            headers.insert(CONTENT_RANGE, format!("bytes */{size}").try_into()?);
            return Ok(Self {
                headers,
                range: None,
                status: StatusCode::RANGE_NOT_SATISFIABLE,
            });
        }
        let range = range.flatten();
        let (mut length, mut status) = (size, StatusCode::OK);
        if let Some(range) = &range {
            let (start, end) = (range.start(), range.end());
            (length, status) = (end - start + 1, StatusCode::PARTIAL_CONTENT);
            let range = format!("bytes {start}-{end}/{size}");
            headers.insert(CONTENT_RANGE, range.try_into()?);
        }
        headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        headers.insert(CONTENT_LENGTH, length.into());
        Ok(Self {
            headers,
            range,
            status,
        })
    }
}

pub fn restrict_xml(mime_type: &str, headers: &mut HeaderMap) {
    if is_xml_type(mime_type) {
        headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(POLICY));
    }
}

pub fn change_headers(upload: &Upload, headers: HeaderMap) -> HeaderMap {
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
