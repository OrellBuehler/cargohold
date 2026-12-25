use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use cargohold_contracts::{
    AccessArgs, Endpoint, Error, File, GenerateInstructions, Req, Response, Result,
    SanitizedCollection, UploadRequest, Value, execute_access, json, json_response,
};
use http::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use crate::{
    address::{origin, parse},
    checks::{check, check_name},
    content::{Content, blocking},
    names::{is_svg, is_xml},
    signed::{now, read_signed, sign, uuid},
    source::Chunks,
};

const BODY_LIMIT: usize = 1024 * 1024;
const DOMAIN: &str = "cargohold-staged-upload-v1";
const FOLDER: &str = ".payload-staged-uploads";
const LIFETIME: Duration = Duration::from_secs(60 * 60);
const MEGABYTE: f64 = 1024.0 * 1024.0;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StagedUpload {
    expires_at: u64,
    id: String,
    #[serde(flatten)]
    upload: UploadRequest,
    user: Option<String>,
}

pub fn root_endpoints() -> Vec<Endpoint> {
    vec![
        Endpoint::post("/upload-instructions", instructions),
        Endpoint::new(Method::PUT, "/upload-instructions/:uploadId", store),
        Endpoint::delete("/upload-instructions/:uploadId", remove),
    ]
}

fn bad_request(message: impl Into<String>) -> Error {
    Error::api(message, StatusCode::BAD_REQUEST)
}

async fn instructions(req: Req) -> Result<Response> {
    let body = req.body.take().collect(BODY_LIMIT).await?;
    if body.is_empty() {
        return Err(bad_request("Content-Type expected to be application/json"));
    }
    let upload =
        read_request(&body).ok_or_else(|| bad_request("Invalid upload instructions request"))?;
    let instructions = upload_instructions(&req, upload, false).await?;
    json_response(StatusCode::OK, &instructions)
}

fn read_request(body: &[u8]) -> Option<UploadRequest> {
    const SAFE_INTEGER: u64 = 1 << 53;
    let request: Value = serde_json::from_slice(body).ok()?;
    let text = |name: &str| Some(request.get(name)?.as_str()?.to_owned());
    let filesize = request.get("filesize")?;
    let whole = filesize
        .as_f64()
        .filter(|size| size.fract() == 0.0 && *size >= 0.0);
    let filesize = filesize.as_u64().or(whole.map(|size| size as u64))?;
    Some(UploadRequest {
        collection_slug: text("collectionSlug")?,
        doc_prefix: match request.get("docPrefix") {
            None => None,
            Some(prefix) => Some(prefix.as_str()?.into()),
        },
        filename: text("filename")?,
        filesize: Some(filesize).filter(|size| *size < SAFE_INTEGER)?,
        mime_type: text("mimeType")?,
    })
}

pub(crate) async fn check_access(req: &Req, collection: &str) -> Result<()> {
    let forbidden = || Error::forbidden(&req.i18n);
    let collection = req.cms.config.collection(collection);
    let collection = collection
        .filter(|_| req.user.is_some())
        .ok_or_else(forbidden)?;
    for rule in [&collection.access.create, &collection.access.update] {
        let args = AccessArgs::new(req, &collection.slug);
        if !execute_access(rule.as_ref(), args, true).await?.is_denied() {
            return Ok(());
        }
    }
    Err(forbidden())
}

pub async fn upload_instructions(
    req: &Req,
    upload: UploadRequest,
    override_access: bool,
) -> Result<Value> {
    let slug = &upload.collection_slug;
    if !override_access {
        check_access(req, slug).await?;
    }
    let collection = req.cms.config.collection(slug);
    let config = collection.and_then(|collection| collection.upload.get());
    let config =
        config.ok_or_else(|| bad_request(format!("Upload collection {slug} was not found")))?;
    let limit = req.cms.config.upload.limits.get("fileSize");
    let limit = limit.and_then(Value::as_f64).filter(|limit| *limit > 0.0);
    if let Some(limit) = limit.filter(|limit| upload.filesize as f64 > *limit) {
        return Err(bad_request(format!(
            "Exceeded file size limit. Limit: {:.2}MB, got: {:.2}MB",
            limit / MEGABYTE,
            upload.filesize as f64 / MEGABYTE
        )));
    }
    let (name, mime_type) = (&upload.filename, &upload.mime_type);
    let is_checked_here = is_svg(name, mime_type)? || is_xml(name, mime_type)?;
    check_name(config, name, mime_type)?;
    match &config.upload_instructions {
        Some(_) if is_checked_here && !config.allow_restricted_file_types => Err(bad_request(
            "SVG and XML files must be uploaded with the document through Payload.",
        )),
        Some(instructions) => {
            let args = GenerateInstructions {
                req: req.clone(),
                upload,
                override_access,
            };
            instructions.generate.call(args).await
        }
        None => stage(req, upload).await,
    }
}

async fn stage(req: &Req, upload: UploadRequest) -> Result<Value> {
    remove_expired(&directory(req, &upload.collection_slug).await?).await?;
    let (name, size) = (upload.filename.clone(), upload.filesize);
    let mime_type = upload.mime_type.clone();
    let staged = StagedUpload {
        expires_at: now() + LIFETIME.as_millis() as u64,
        id: uuid()?,
        upload,
        user: user(req),
    };
    let id = sign(req, DOMAIN, &staged)?;
    let config = &req.cms.config;
    let base = match config.server_url.as_str() {
        "" => String::new(),
        url => origin(&parse(url, None)?),
    };
    let api = match config.routes.api.as_str() {
        "/" => "",
        api => api,
    };
    Ok(json!({
        "type": "http",
        "file": {
            "filename": name,
            "mimeType": mime_type,
            "size": size,
            "uploadReference": { "uploadId": id },
        },
        "request": {
            "headers": { "Content-Length": size.to_string(), "Content-Type": mime_type },
            "method": "PUT",
            "url": format!("{base}{api}/upload-instructions/{id}"),
        },
    }))
}

fn user(req: &Req) -> Option<String> {
    let user = req.user.as_ref()?;
    let id = match user.get("id") {
        Some(Value::String(id)) => id.clone(),
        id => id.unwrap_or(&Value::Null).to_string(),
    };
    Some(format!("{}:{id}", user.collection()))
}

pub(crate) fn temp_directory(req: &Req) -> PathBuf {
    let configured = req.cms.config.upload.temp_file_dir.as_deref();
    let configured = configured.filter(|path| !path.is_empty());
    configured.map_or_else(std::env::temp_dir, Into::into)
}

async fn directory(req: &Req, slug: &str) -> Result<PathBuf> {
    let collection = req.cms.config.collection(slug);
    let upload = collection.and_then(|collection| collection.upload.get());
    let base = match upload.filter(|upload| !upload.disable_local_storage) {
        Some(upload) => {
            let folder = upload.static_dir.as_deref();
            folder
                .filter(|path| !path.is_empty())
                .unwrap_or(slug)
                .into()
        }
        None => temp_directory(req),
    };
    let directory = std::path::absolute(base)?.join(FOLDER);
    tokio::fs::create_dir_all(&directory).await?;
    Ok(directory)
}

async fn remove_expired(directory: &Path) -> Result<()> {
    let expired = SystemTime::now() - LIFETIME;
    let mut entries = tokio::fs::read_dir(directory).await?;
    while let Some(entry) = entries.next_entry().await? {
        let changed = entry
            .metadata()
            .await
            .and_then(|metadata| metadata.modified());
        if changed.is_ok_and(|changed| changed < expired) {
            remove_file(&entry.path()).await?;
        }
    }
    Ok(())
}

pub(crate) async fn remove_file(path: &Path) -> io::Result<()> {
    match tokio::fs::remove_file(path).await {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn staged_upload(req: &Req, id: &str) -> Result<StagedUpload> {
    let staged: Option<StagedUpload> = read_signed(req, DOMAIN, id);
    let staged = staged.filter(|staged| staged.expires_at > now());
    staged.ok_or_else(|| bad_request("Invalid or expired staged upload."))
}

fn requested(req: &Req) -> Result<StagedUpload> {
    let id = req.route_params.get("uploadId").and_then(Value::as_str);
    staged_upload(req, id.unwrap_or_default())
}

struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

async fn store(req: Req) -> Result<Response> {
    let StagedUpload { id, upload, .. } = requested(&req)?;
    let directory = directory(&req, &upload.collection_slug).await?;
    let path = directory.join(format!("{id}.{}.part", uuid()?));
    let mut file = tokio::fs::File::create_new(&path).await?;
    let part = Part(path.clone());
    let mut size = 0;
    let mut chunks = Chunks::from(req.body.take());
    while let Some(chunk) = chunks.next().await? {
        size += chunk.len() as u64;
        if size > upload.filesize {
            return Err(bad_request("Uploaded file is larger than expected."));
        }
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    drop(file);
    if size != upload.filesize {
        return Err(bad_request(
            "Uploaded file size does not match the expected size.",
        ));
    }
    let collection = req.cms.collection(&upload.collection_slug)?.clone();
    blocking(move || {
        let config = collection.upload.get();
        let config = config.ok_or_else(|| bad_request("Invalid upload collection."))?;
        let content = Content::open(&path)?;
        check(config, &content, &upload.filename, &upload.mime_type)
    })
    .await?;
    tokio::fs::rename(&part.0, directory.join(id)).await?;
    no_content()
}

async fn remove(req: Req) -> Result<Response> {
    let StagedUpload { id, upload, .. } = requested(&req)?;
    let directory = directory(&req, &upload.collection_slug).await?;
    remove_file(&directory.join(id)).await?;
    no_content()
}

fn no_content() -> Result<Response> {
    let mut response = Response::default();
    *response.status_mut() = StatusCode::NO_CONTENT;
    Ok(response)
}

pub(crate) async fn staged_file(
    req: &Req,
    collection: &SanitizedCollection,
    id: &Value,
) -> Result<File> {
    let id = id
        .as_str()
        .ok_or_else(|| bad_request("Invalid staged upload."))?;
    let staged = staged_upload(req, id)?;
    if staged.upload.collection_slug != collection.slug || staged.user != user(req) {
        return Err(Error::forbidden(&req.i18n));
    }
    let UploadRequest {
        filename,
        filesize,
        mime_type,
        ..
    } = staged.upload;
    let path = directory(req, &collection.slug).await?.join(staged.id);
    let data = tokio::fs::read(&path).await;
    let data = data.map_err(|_| bad_request("Staged upload was not found."))?;
    remove_file(&path).await?;
    if data.len() as u64 != filesize {
        return Err(bad_request("Staged upload is incomplete."));
    }
    Ok(File {
        name: filename,
        mimetype: mime_type,
        size: filesize,
        data: data.into(),
        ..File::default()
    })
}
