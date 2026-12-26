use std::sync::Arc;

use cargohold_contracts::{
    CompletedUpload, Create, Document, DocumentExt, Error, FallbackLocale, FindById, Id, Locale,
    Req, RequestOptions, Result, SegmentedUpload, SegmentedUploads, StoredSegment, UpdateById,
    Value, Where, db, document, field, json,
};
use http::StatusCode;
use serde::{Deserialize, Deserializer, Serialize};
use tracing::warn;

use super::{
    REFERENCE_LIFETIME, check_session, find, given, lease, object,
    record::{Action, Session, Status, iso_in, reservation_key},
    refuse, segmented,
    sweep::{clean_up, late_cleanup},
};
use crate::{cleanup::db_context, receipt::Receipt, received::received_file};

const INTENT_LIMIT: usize = 256 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOptions {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "given"
    )]
    pub fallback_locale: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "given"
    )]
    pub locale: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "given"
    )]
    pub publish_all_locales: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "given"
    )]
    pub upload_edits: Option<Document>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Save {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "given"
    )]
    pub data: Option<Document>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "given"
    )]
    pub draft: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "given_options"
    )]
    pub options: Option<SaveOptions>,
}

fn given_options<'de, D: Deserializer<'de>>(source: D) -> Result<Option<SaveOptions>, D::Error> {
    object(source).map(Some)
}

pub enum Outcome {
    Committing(Session),
    Saved { doc: Document, session: Session },
    Stored { file: Value, session: Session },
}

impl SaveOptions {
    fn apply(&self, req: &Req) -> Req {
        let mut req = req.clone();
        if let Some(edits) = &self.upload_edits {
            req = req.with(|parts| {
                let mut query = Document::clone(&parts.query);
                query.insert("uploadEdits".into(), edits.clone().into());
                parts.query = Arc::new(query);
            });
        }
        let Some(locale) = self.locale.as_deref().filter(|locale| !locale.is_empty()) else {
            return req;
        };
        let localization = req.cms.config.localization.as_ref();
        let locale = match (localization, Locale::from(locale)) {
            (Some(localization), Locale::Code(code))
                if localization.fallback && localization.locale(&code).is_none() =>
            {
                localization.default_locale.as_str().into()
            }
            (_, locale) => locale,
        };
        req.cms.request(RequestOptions {
            req: Some(req.clone()),
            locale: Some(locale),
            fallback_locale: self.fallback_locale.as_deref().map(FallbackLocale::from),
            ..RequestOptions::default()
        })
    }
}

pub async fn stored_segments(
    segments: &dyn SegmentedUploads,
    session: &Session,
    upload: SegmentedUpload<'_>,
) -> Result<Vec<StoredSegment>> {
    if stored_size(segments, upload).await?.is_none() {
        return segments.stored_segments(upload).await;
    }
    let segments = session.transfer.segments.iter();
    let segments = segments.map(|segment| StoredSegment {
        number: segment.number,
        size: segment.end - segment.start,
    });
    Ok(segments.collect())
}

async fn stored_size(
    segments: &dyn SegmentedUploads,
    upload: SegmentedUpload<'_>,
) -> Result<Option<u64>> {
    match segments.reports_size() {
        true => segments.stored_size(upload).await,
        false => Ok(None),
    }
}

async fn commit(req: &Req, session: &Session) -> Result<Session> {
    if session.storage_completed_at.is_some() {
        return Ok(session.clone());
    }
    let segments = segmented(req, &session.collection_slug)?.1;
    let upload = session.started_upload(req)?;
    let size = match stored_size(&*segments, upload).await? {
        Some(size) => {
            if let Err(cause) = segments.clean_segments(upload).await {
                let id = &session.id;
                warn!("Could not remove the staged segments of upload session {id}: {cause:?}");
            }
            size
        }
        None => {
            let stored = segments.stored_segments(upload).await?;
            let missing = session.missing(&stored).len();
            if missing > 0 {
                let count = session.transfer.segments.len();
                let message =
                    format!("Upload is incomplete: {missing} of {count} segments are missing.");
                return Err(Error::api(message, StatusCode::CONFLICT));
            }
            match segments.complete(upload, &stored).await? {
                CompletedUpload::Stored { size } => size,
                CompletedUpload::Continues(state) => {
                    let mut storage = session.storage.clone();
                    storage.provider_state = Some(state);
                    return session.change(req, document! { "storage": storage }).await;
                }
            }
        }
    };
    if size == session.file.size {
        let mut data = late_cleanup(req, session);
        data.insert("storageCompletedAt".into(), iso_in(0).into());
        return session.change(req, data).await;
    }
    let message = "Stored object size does not match the declared file size.";
    let failed = document! {
        "error": {
            "attempts": 1,
            "message": "The upload could not be completed.",
            "retryable": false,
        },
        "reservationKey": reservation_key("", None)?,
        "status": Status::Failed,
    };
    session.change(req, failed).await?;
    Err(refuse(message))
}

fn reference(req: &Req, session: &Session) -> Result<Value> {
    let object = session.started_upload(req)?.object;
    let receipt = Receipt {
        collection_slug: session.collection_slug.clone(),
        file_prefix: object.prefix.clone(),
        filename: object.filename.clone(),
        object_key: Some(object.object_key.clone()),
        storage_file_path: object.storage_file_path.clone(),
        upload_session_id: Some(session.id.clone()),
        ..Receipt::default()
    };
    Ok(json!({
        "filename": object.filename.as_str(),
        "mimeType": session.file.mime_type.as_str(),
        "size": session.file.size,
        "uploadReference": {
            "_objectKey": object.object_key.as_str(),
            "prefix": object.prefix.as_str(),
            "signedReceipt": receipt.sign(req)?,
        },
    }))
}

pub async fn store(req: &Req) -> Result<Outcome> {
    let mut session = find(req).await?;
    session.check_open()?;
    check_session(req, &session).await?;
    if session.storage_completed_at.is_none() {
        let leased = lease(req, &session).await?;
        let committed = commit(req, &leased).await;
        let free = document! { "finalizingUntil": null };
        let freed = leased.change(req, free).await;
        session = committed.and(freed)?;
        if session.storage_completed_at.is_none() {
            return Ok(Outcome::Committing(session));
        }
    }
    let file = reference(req, &session)?;
    let held = document! { "fileReferencesValidUntil": iso_in(REFERENCE_LIFETIME) };
    let session = session.change_open(req, held).await?;
    Ok(Outcome::Stored { file, session })
}

pub async fn keep_intent(req: &Req, save: Save) -> Result<Session> {
    let session = find(req).await?;
    session.check_open()?;
    check_session(req, &session).await?;
    let mut intent = json!(save);
    let sized = json!({ "data": intent["data"], "options": save.options });
    if sized.to_string().len() > INTENT_LIMIT {
        return Err(Error::api(
            "Document data is too large to keep with the upload.",
            StatusCode::PAYLOAD_TOO_LARGE,
        ));
    }
    intent["submittedAt"] = iso_in(0).into();
    session.change(req, document! { "intent": intent }).await
}

pub async fn drop_intent(req: &Req) -> Result<Session> {
    let session = find(req).await?;
    session.check_open()?;
    check_session(req, &session).await?;
    session.change_open(req, document! { "intent": null }).await
}

async fn claimed_by(req: &Req, session: &Session) -> Result<Option<String>> {
    let Some(object) = &session.storage.object else {
        return Ok(None);
    };
    let slug = session.collection_slug.as_str();
    let has_key = |start: &str| {
        Where::any_of(["_objectKey", "original._objectKey"].map(|path| {
            let path = format!("{start}{path}");
            field(path).equals(object.object_key.as_str())
        }))
    };
    let (db, context) = (&req.cms.db, db_context(req));
    let find = db::FindOne::new(slug).filter(has_key(""));
    let found = db.find_one(&context, find).await?;
    if let Some(id) = found.as_ref().and_then(Document::id) {
        return Ok(Some(id.to_string()));
    }
    let collection = req.cms.config.collection(slug);
    if !collection.is_some_and(|collection| collection.versions.is_enabled()) {
        return Ok(None);
    }
    let find = db::Find::new(slug)
        .filter(has_key("version."))
        .limit(1)
        .pagination(false);
    let found = db.find_versions(&context, find).await?;
    let parent = found.docs.first().and_then(|version| version.get("parent"));
    Ok(parent.and_then(Id::from_value).map(|id| id.to_string()))
}

pub async fn reconcile(req: &Req, session: Session) -> Result<Session> {
    let is_settled = session.storage_completed_at.is_none()
        || session.document_id.is_some()
        || session.status == Status::Failed;
    if is_settled {
        return Ok(session);
    }
    match claimed_by(req, &session).await? {
        Some(id) => mark_completed(req, &session, id).await,
        None => Ok(session),
    }
}

async fn mark_completed(req: &Req, session: &Session, id: String) -> Result<Session> {
    let completed = document! {
        "completedAt": iso_in(0),
        "documentID": id,
        "error": null,
        "status": Status::Completed,
    };
    session.end(req, completed).await
}

async fn target(req: &Req, session: &Session, id: &str) -> Result<Document> {
    let find = FindById::new(session.collection_slug.as_str(), id);
    let found = req
        .cms
        .operations
        .read
        .find_by_id(req.clone(), find)
        .await?;
    found.ok_or_else(|| Error::not_found(&req.i18n))
}

pub async fn finish(req: &Req, given: Save) -> Result<Outcome> {
    let session = find(req).await?;
    let save = match (&given.data, &session.intent) {
        (None, Some(intent)) => serde_json::from_value(intent.clone())?,
        (None, None) => Save::default(),
        _ => given,
    };
    let options = save.options.unwrap_or_default();
    let req = &options.apply(req);
    if session.status == Status::Completed
        && let Some(id) = &session.document_id
    {
        let doc = target(req, &session, id).await?;
        return Ok(Outcome::Saved { doc, session });
    }
    session.check_open()?;
    check_session(req, &session).await?;
    let data = save
        .data
        .ok_or_else(|| refuse("Document data is required to finish this upload."))?;
    let leased = lease(req, &session).await?;
    let draft = save.draft.unwrap_or_default();
    let outcome = write(req, &leased, data, draft, options.publish_all_locales).await;
    let session = match &outcome {
        Ok(Outcome::Committing(session) | Outcome::Saved { session, .. }) => session.clone(),
        Ok(Outcome::Stored { session, .. }) => session.clone(),
        Err(cause) => leased.record_error(req, cause, true).await?,
    };
    if session.status == Status::Active {
        let free = document! { "finalizingUntil": null, "status": Status::Pending };
        session.change(req, free).await?;
    }
    outcome
}

async fn write(
    req: &Req,
    session: &Session,
    data: Document,
    draft: bool,
    publish_all_locales: Option<bool>,
) -> Result<Outcome> {
    let session = commit(req, session).await?;
    if session.storage_completed_at.is_none() {
        return Ok(Outcome::Committing(session));
    }
    if let Some(id) = claimed_by(req, &session).await? {
        let session = mark_completed(req, &session, id.clone()).await?;
        let doc = target(req, &session, &id).await?;
        return Ok(Outcome::Saved { doc, session });
    }
    let slug = session.collection_slug.as_str();
    let collection = req.cms.collection(slug)?;
    let file = received_file(req, collection, reference(req, &session)?).await?;
    let temp_file = file.temp_file_path.clone();
    let write = &req.cms.operations.write;
    let doc = match session.operation {
        Action::Create => {
            let mut create = Create::new(slug, data).draft(draft).file(file);
            create.publish_all_locales = publish_all_locales;
            write.create(req.clone(), create).await
        }
        Action::Update => {
            let id = session.target_id.as_deref().unwrap_or_default();
            let mut update = UpdateById::new(slug, id, data).draft(draft).file(file);
            update.publish_all_locales = publish_all_locales;
            write.update_by_id(req.clone(), update).await
        }
    };
    if let Some(path) = temp_file {
        let _ = tokio::fs::remove_file(path).await;
    }
    let doc = doc?;
    let id = doc.id().unwrap_or_default().to_string();
    let session = mark_completed(req, &session, id).await?;
    Ok(Outcome::Saved { doc, session })
}

pub async fn cancel(req: &Req) -> Result<Session> {
    let session = reconcile(req, find(req).await?).await?;
    match session.status {
        Status::Completed => {
            return Err(Error::api(
                "A completed upload cannot be cancelled.",
                StatusCode::CONFLICT,
            ));
        }
        Status::Cancelled => return Ok(session),
        _ => {}
    }
    let session = match session.status {
        Status::Failed => session,
        _ => lease(req, &session).await?,
    };
    let cancelled = document! {
        "cancelledAt": iso_in(0),
        "cancelReason": "user",
        "status": Status::Cancelled,
    };
    let session = session.end(req, cancelled).await?;
    clean_up(req, session).await
}
