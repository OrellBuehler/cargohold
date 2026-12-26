use cargohold_contracts::{
    Error, Req, Result, SegmentedUploads, Sort, UploadRequest, Value, db, document, json,
};
use http::StatusCode;
use serde::Deserialize;
use tracing::error;

use super::{
    check_session, check_target, find,
    finish::reconcile,
    given, is_own, lease, object,
    plan::plan_segments,
    record::{Action, SLUG, Session, Status, UploadedFile, is_open, iso_in, reservation_key},
    refuse, segmented,
    sweep::sweep,
};
use crate::{
    checks::{check_client_upload, check_name},
    cleanup::db_context,
};

const ATTEMPTS: usize = 3;
const INSTRUCTION_LIFETIME: u64 = 15 * 60;
const LIFETIME: i64 = 7 * 24 * 60 * 60 * 1000;
const MAX_ACTIVE: u64 = 10;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSession {
    pub collection_slug: String,
    #[serde(default, deserialize_with = "given")]
    pub doc_prefix: Option<String>,
    #[serde(deserialize_with = "object")]
    pub file: UploadedFile,
    pub operation: Action,
    #[serde(default, rename = "targetID", deserialize_with = "given")]
    pub target_id: Option<String>,
}

fn is_permanent(error: &Error) -> bool {
    let is_retried = [StatusCode::REQUEST_TIMEOUT, StatusCode::TOO_MANY_REQUESTS];
    error.is_public && error.status.is_client_error() && !is_retried.contains(&error.status)
}

pub async fn start(req: &Req, new: NewSession) -> Result<Session> {
    is_own(req)?;
    let NewSession {
        collection_slug: slug,
        doc_prefix,
        file,
        operation,
        target_id,
    } = new;
    let (collection, segments) = segmented(req, &slug)?;
    if operation == Action::Update && target_id.as_deref().is_none_or(str::is_empty) {
        return Err(refuse("Replacing a file requires a target document ID."));
    }
    check_target(req, &slug, operation, target_id.as_deref()).await?;
    segments.authorize(req, &slug).await?;
    let upload = collection
        .upload
        .get()
        .ok_or_else(|| Error::forbidden(&req.i18n))?;
    check_client_upload(upload, &file.filename, &file.mime_type)?;
    let settings = &req.cms.config.upload;
    let limit = settings.limits.get("fileSize").and_then(Value::as_f64);
    if limit.is_some_and(|limit| limit > 0.0 && file.size as f64 > limit) {
        return Err(refuse("Exceeded file size limit."));
    }
    check_name(upload, &file.filename, &file.mime_type)?;

    let open = list(req).await?.len() as u64;
    let option = |name: &str| settings.sessions.get(name);
    if open
        >= option("maxActive")
            .and_then(Value::as_u64)
            .unwrap_or(MAX_ACTIVE)
    {
        return Err(Error::api(
            format!("You have {open} unfinished uploads. Finish or cancel one to start another."),
            StatusCode::TOO_MANY_REQUESTS,
        ));
    }
    let transfer = plan_segments(&upload.transfer, &segments.limits(), file.size)?;
    let user = req
        .user
        .as_ref()
        .ok_or_else(|| Error::forbidden(&req.i18n))?;
    let mut storage = document! { "object": null, "providerState": null };
    storage.extend(doc_prefix.map(|prefix| ("docPrefix".into(), prefix.into())));
    let now = iso_in(0);
    let lifetime = option("expiresIn").and_then(Value::as_i64);
    let data = document! {
        "collectionSlug": slug,
        "createdAt": now.as_str(),
        "expiresAt": iso_in(lifetime.unwrap_or(LIFETIME)),
        "file": file,
        "lastActivityAt": now.as_str(),
        "operation": operation,
        "ownerCollection": user.collection(),
        "ownerID": super::owner_id(user.get("id")),
        "reservationKey": reservation_key("", None)?,
        "status": Status::Pending,
        "storage": storage,
        "targetID": target_id,
        "transfer": transfer,
        "updatedAt": now.as_str(),
    };
    let create = db::Create::new(SLUG, data);
    let session = Session::read(req.cms.db.create(&db_context(req), create).await?)?;
    let cause = match initiate(req, &*segments, &session).await {
        Ok(session) => return Ok(session),
        Err(cause) => cause,
    };
    let is_permanent = is_permanent(&cause);
    if !cause.is_public {
        error!("Failed to initiate upload session storage: {cause:?}");
    }
    let session = session.record_error(req, &cause, !is_permanent).await?;
    if is_permanent {
        let failed = document! { "status": Status::Failed };
        session.change(req, failed).await?;
        return Err(cause);
    }
    Ok(session)
}

async fn initiate(
    req: &Req,
    segments: &dyn SegmentedUploads,
    session: &Session,
) -> Result<Session> {
    let slug = &session.collection_slug;
    let upload = UploadRequest {
        collection_slug: slug.clone(),
        doc_prefix: session.storage.doc_prefix.clone(),
        filename: session.file.filename.clone(),
        filesize: session.file.size,
        mime_type: session.file.mime_type.clone(),
    };
    let mut attempt = 1;
    loop {
        let (object, state) = segments.initiate(req, &upload).await?;
        let filename = object.storage_file_path.rsplit('/').next();
        let filename = filename.map(str::to_owned);
        let mut started = session.clone();
        started.storage.object = Some(object);
        started.storage.provider_state = Some(state);
        let data = document! {
            "error": null,
            "reservationKey": reservation_key(slug, filename.as_deref())?,
            "reservedFilename": filename,
            "storage": started.storage,
        };
        let cause = match session.change(req, data).await {
            Ok(session) => return Ok(session),
            Err(cause) => cause,
        };
        segments.abort(started.started_upload(req)?).await?;
        if !cause.is("ValidationError") || attempt >= ATTEMPTS {
            return Err(cause);
        }
        attempt += 1;
    }
}

async fn initiated(
    req: &Req,
    segments: &dyn SegmentedUploads,
    session: Session,
) -> Result<Session> {
    if session.storage.object.is_some() {
        return Ok(session);
    }
    let leased = match lease(req, &session).await {
        Ok(leased) => leased,
        Err(cause) => {
            let latest = find(req).await?;
            return match latest.storage.object {
                Some(_) => Ok(latest),
                None => Err(cause),
            };
        }
    };
    let started = initiate(req, segments, &leased).await;
    let free = document! { "finalizingUntil": null };
    let freed = leased.change(req, free).await;
    started.and(freed)
}

pub async fn list(req: &Req) -> Result<Vec<Session>> {
    let own = is_own(req)?;
    sweep(req).await?;
    let find = db::Find::new(SLUG)
        .filter(own.and(is_open()))
        .limit(0)
        .pagination(false)
        .sort(Sort::from("-lastActivityAt"));
    let found = req.cms.db.find(&db_context(req), find).await?;
    let mut sessions = Vec::new();
    for doc in found.docs {
        let session = reconcile(req, Session::read(doc)?).await?;
        if session.status.is_open() {
            sessions.push(session);
        }
    }
    Ok(sessions)
}

pub async fn instructions(req: &Req) -> Result<Value> {
    let session = find(req).await?;
    session.check_open()?;
    check_session(req, &session).await?;
    let slug = session.collection_slug.clone();
    let segments = segmented(req, &slug)?.1;
    let session = initiated(req, &*segments, session).await?;
    if session.storage_completed_at.is_some() {
        return Ok(json!({ "requests": [], "session": session.public(&[]) }));
    }
    let upload = session.started_upload(req)?;
    let stored = super::finish::stored_segments(&*segments, &session, upload).await?;
    let missing = session.missing(&stored);
    let count = usize::try_from(session.transfer.concurrency * 2)?;
    let next = &missing[..missing.len().min(count)];
    let requests = match next.is_empty() {
        true => Vec::new(),
        false => {
            let mime_type = &session.file.mime_type;
            let requests =
                segments.segment_requests(upload, &slug, mime_type, INSTRUCTION_LIFETIME, next);
            requests.await?
        }
    };
    let active = document! {
        "error": null,
        "lastActivityAt": iso_in(0),
        "status": Status::Active,
    };
    let session = session.change_open(req, active).await?;
    let public = session.public(&stored);
    Ok(json!({ "requests": requests, "session": public }))
}
