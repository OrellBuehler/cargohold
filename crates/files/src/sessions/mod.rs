mod finish;
mod plan;
mod record;
mod start;
mod sweep;

use std::sync::Arc;

use cargohold_contracts::{
    AccessArgs, Document, Endpoint, Error, Id, Req, Response, Result, SanitizedCollection,
    SegmentedUploads, Value, Where, db, document, execute_access, field, json, json_response,
};
use http::StatusCode;
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, Error as _},
};

use crate::cleanup::db_context;
use finish::{Outcome, Save};
use record::{Action, SLUG, Session, Status, change_if, iso_in};
use start::NewSession;

const BODY_LIMIT: usize = 64 * 1024 * 1024;
const LEASE: i64 = 10 * 60 * 1000;
const REFERENCE_LIFETIME: i64 = crate::receipt::LIFETIME as i64;

pub fn session_endpoints() -> Vec<Endpoint> {
    vec![
        Endpoint::post("/", create),
        Endpoint::get("/", async |req: Req| {
            let sessions = start::list(&req).await?;
            let docs: Vec<_> = sessions.iter().map(|session| session.public(&[])).collect();
            json_response(StatusCode::OK, &json!({ "docs": docs }))
        }),
        Endpoint::get("/:id", async |req: Req| {
            let session = finish::reconcile(&req, find(&req).await?).await?;
            json_response(StatusCode::OK, &session.public(&[]))
        }),
        Endpoint::post("/:id/instructions", async |req: Req| {
            let answer = to_the_end(async move { start::instructions(&req).await });
            json_response(StatusCode::OK, &answer.await?)
        }),
        Endpoint::post("/:id/storage", async |req: Req| {
            to_the_end(async move { finish::store(&req).await })
                .await?
                .answer()
        }),
        Endpoint::post("/:id/intent", async |req: Req| {
            let message = "Invalid upload session intent request.";
            let save = read::<Save>(&req, message, false).await?;
            let is_whole = save.data.is_some();
            let save = is_whole.then_some(save).ok_or_else(|| refuse(message))?;
            let session = finish::keep_intent(&req, save).await?;
            json_response(StatusCode::OK, &session.public(&[]))
        }),
        Endpoint::delete("/:id/intent", async |req: Req| {
            let session = finish::drop_intent(&req).await?;
            json_response(StatusCode::OK, &session.public(&[]))
        }),
        Endpoint::post("/:id/complete", async |req: Req| {
            let message = "Invalid upload session completion request.";
            let save = read(&req, message, true).await?;
            to_the_end(async move { finish::finish(&req, save).await })
                .await?
                .answer()
        }),
        Endpoint::delete("/:id", async |req: Req| {
            let session = to_the_end(async move { finish::cancel(&req).await });
            json_response(StatusCode::OK, &session.await?.public(&[]))
        }),
    ]
}

async fn create(req: Req) -> Result<Response> {
    let message = "Invalid upload session request.";
    let new: NewSession = read(&req, message, false).await?;
    if new.file.size == 0 {
        return Err(refuse(message));
    }
    let session = to_the_end(async move { start::start(&req, new).await });
    json_response(StatusCode::CREATED, &session.await?.public(&[]))
}

impl Outcome {
    fn answer(self) -> Result<Response> {
        let (status, body) = match self {
            Self::Committing(session) => {
                let session = session.public(&[]);
                let body = json!({ "committing": true, "session": session });
                (StatusCode::ACCEPTED, body)
            }
            Self::Saved { doc, session } => {
                let body = json!({ "doc": doc, "session": session.public(&[]) });
                (StatusCode::OK, body)
            }
            Self::Stored { file, session } => {
                let body = json!({ "file": file, "session": session.public(&[]) });
                (StatusCode::OK, body)
            }
        };
        json_response(status, &body)
    }
}

fn refuse(message: impl Into<String>) -> Error {
    Error::api(message, StatusCode::BAD_REQUEST)
}

fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(source: D) -> Result<Option<T>, D::Error> {
    T::deserialize(source).map(Some)
}

fn object<'de, D: Deserializer<'de>, T: DeserializeOwned>(source: D) -> Result<T, D::Error> {
    let object = Document::deserialize(source)?;
    serde_json::from_value(object.into()).map_err(D::Error::custom)
}

async fn read<T: DeserializeOwned>(req: &Req, message: &str, is_optional: bool) -> Result<T> {
    let body = req.body.take().collect(BODY_LIMIT).await?;
    let body: Value = match (body.is_empty(), is_optional) {
        (true, true) => json!({}),
        (true, false) => return Err(refuse("Content-Type expected to be application/json")),
        _ => serde_json::from_slice(&body).map_err(|_| refuse("Invalid JSON body."))?,
    };
    object(body).map_err(|_| refuse(message))
}

async fn to_the_end<T: Send + 'static>(
    work: impl Future<Output = Result<T>> + Send + 'static,
) -> Result<T> {
    tokio::spawn(work).await?
}

fn is_own(req: &Req) -> Result<Where> {
    let user = req.user.as_ref();
    let user = user.ok_or_else(|| Error::forbidden(&req.i18n))?;
    Ok(field("ownerCollection")
        .equals(user.collection())
        .and(field("ownerID").equals(owner_id(user.get("id")))))
}

fn owner_id(id: Option<&Value>) -> String {
    let id = id.and_then(Id::from_value);
    id.map(|id| id.to_string()).unwrap_or_default()
}

async fn find(req: &Req) -> Result<Session> {
    let id = req.route_params.get("id").and_then(Id::from_value);
    let id = id.ok_or_else(|| refuse("Missing upload session ID."))?;
    let filter = field("id").equals(id).and(is_own(req)?);
    let find = db::FindOne::new(SLUG).filter(filter);
    let found = req.cms.db.find_one(&db_context(req), find).await?;
    Session::read(found.ok_or_else(|| Error::not_found(&req.i18n))?)
}

fn segments_of(
    req: &Req,
    slug: &str,
) -> Option<(Arc<SanitizedCollection>, Arc<dyn SegmentedUploads>)> {
    let collection = req.cms.config.collection(slug)?;
    let instructions = collection.upload.get()?.upload_instructions.as_ref()?;
    Some((collection.clone(), instructions.segments.clone()?))
}

fn segmented(
    req: &Req,
    slug: &str,
) -> Result<(Arc<SanitizedCollection>, Arc<dyn SegmentedUploads>)> {
    segments_of(req, slug).ok_or_else(|| {
        refuse(format!(
            "Collection {slug} does not support upload sessions."
        ))
    })
}

async fn check_target(req: &Req, slug: &str, action: Action, target: Option<&str>) -> Result<()> {
    let forbidden = || Error::forbidden(&req.i18n);
    let collection = req.cms.config.collection(slug).ok_or_else(forbidden)?;
    let args = AccessArgs::new(req, slug);
    if action == Action::Create {
        let rule = collection.access.create.as_ref();
        return execute_access(rule, args, false).await.map(drop);
    }
    let id = target.map(Id::from);
    let args = AccessArgs {
        id: id.clone(),
        ..args
    };
    let access = execute_access(collection.access.update.as_ref(), args, false).await?;
    let own = field("id").equals(id.unwrap_or_default());
    let find = db::FindOne::new(slug).filter(match access.filter() {
        Some(filter) => own.and(filter),
        None => own,
    });
    match req.cms.db.find_one(&db_context(req), find).await? {
        Some(_) => Ok(()),
        None => Err(forbidden()),
    }
}

async fn check_session(req: &Req, session: &Session) -> Result<()> {
    let slug = &session.collection_slug;
    check_target(req, slug, session.operation, session.target_id.as_deref()).await?;
    segmented(req, slug)?.1.authorize(req, slug).await
}

async fn try_lease(req: &Req, session: &Session) -> Result<Option<Session>> {
    let data = document! {
        "finalizingUntil": iso_in(LEASE),
        "lastActivityAt": iso_in(0),
        "status": Status::Active,
    };
    let conditions = [record::is_open(), record::is_free("finalizingUntil")];
    change_if(req, &session.id, conditions, data).await
}

async fn lease(req: &Req, session: &Session) -> Result<Session> {
    try_lease(req, session).await?.ok_or_else(|| {
        let message = "Another request is already working on this upload. Try again shortly.";
        Error::api(message, StatusCode::CONFLICT)
    })
}

pub(crate) async fn is_reserved(req: &Req, slug: &str, filename: &str) -> Result<bool> {
    if segments_of(req, slug).is_none() {
        return Ok(false);
    }
    let count = db::Count::new(SLUG).filter(Where::all_of([
        field("collectionSlug").equals(slug),
        field("reservedFilename").equals(filename),
        record::is_open(),
    ]));
    let count = req.cms.db.count(&db_context(req), count).await?;
    Ok(count.total_docs > 0)
}

pub(crate) async fn hold(req: &Req, id: &Value) -> Result<()> {
    let conditions = [
        field("cleanupCompletedAt").exists(false),
        Where::any_of([record::is_open(), record::is_free("finalizingUntil")]),
    ];
    let data = document! {
        "fileReferencesValidUntil": iso_in(REFERENCE_LIFETIME),
    };
    match change_if(req, id, conditions, data).await? {
        Some(_) => Ok(()),
        None => Err(crate::receipt::invalid_reference()),
    }
}
