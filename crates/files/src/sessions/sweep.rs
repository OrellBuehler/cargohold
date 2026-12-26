use cargohold_contracts::{Document, Req, Result, Sort, Value, Where, db, document, field};
use tracing::error;

use super::{
    LEASE,
    finish::reconcile,
    record::{SLUG, Session, Status, change_if, is_free, is_open, iso_in},
    segments_of, try_lease,
};
use crate::cleanup::db_context;

const ATTEMPTS: i64 = 5;
const BATCH: i64 = 10;
const LATE: i64 = 60 * 60 * 1000;

async fn batch(req: &Req, sort: &str, filter: Where) -> Result<Vec<Session>> {
    let find = db::Find::new(SLUG)
        .filter(filter)
        .limit(BATCH)
        .pagination(false)
        .sort(Sort::from(sort));
    let found = req.cms.db.find(&db_context(req), find).await?;
    found.docs.into_iter().map(Session::read).collect()
}

fn needs_cleanup() -> Where {
    Where::all_of([
        field("status").is_in(vec![Value::from("cancelled"), "failed".into()]),
        field("cleanupCompletedAt").exists(false),
        is_free("fileReferencesValidUntil"),
    ])
}

pub async fn sweep(req: &Req) -> Result<()> {
    let is_past = |name: &str| field(name).less_than(iso_in(0));
    let expired = batch(req, "expiresAt", is_open().and(is_past("expiresAt"))).await?;
    let ended = batch(req, "updatedAt", needs_cleanup()).await?;
    let late = is_past("stagingCleanupDueAt");
    let late = batch(req, "stagingCleanupDueAt", late).await?;
    for session in expired.into_iter().chain(ended) {
        let id = session.id.clone();
        if let Err(cause) = sweep_session(req, session).await {
            error!("Failed to clean up upload session {id}: {cause:?}");
        }
    }
    for session in late {
        clean_late_segments(req, session).await?;
    }
    Ok(())
}

async fn sweep_session(req: &Req, session: Session) -> Result<()> {
    let session = reconcile(req, session).await?;
    let session = match session.status {
        Status::Completed => return Ok(()),
        Status::Active | Status::Pending => {
            let Some(session) = try_lease(req, &session).await? else {
                return Ok(());
            };
            let expired = document! {
                "cancelledAt": iso_in(0),
                "cancelReason": "expired",
                "status": Status::Cancelled,
            };
            session.end(req, expired).await?
        }
        _ => session,
    };
    let cleaned = clean_up(req, session.clone()).await;
    if let Err(cause) = &cleaned {
        let _ = session.record_error(req, cause, true).await;
    }
    cleaned.map(drop)
}

pub async fn clean_up(req: &Req, session: Session) -> Result<Session> {
    if session.has_valid_references() {
        return Ok(session);
    }
    let segments = segments_of(req, &session.collection_slug).map(|(_, segments)| segments);
    let mut claimed = session;
    if let Some(segments) = segments
        && claimed.upload(req).is_some()
    {
        let conditions = [needs_cleanup(), is_free("finalizingUntil")];
        let data = document! { "finalizingUntil": iso_in(LEASE) };
        match change_if(req, &claimed.id, conditions, data).await? {
            Some(session) => claimed = session,
            None => return Ok(claimed),
        }
        segments.abort(claimed.started_upload(req)?).await?;
    }
    let mut data = late_cleanup(req, &claimed);
    data.extend(document! {
        "cleanupCompletedAt": iso_in(0),
        "finalizingUntil": null,
    });
    claimed.change(req, data).await
}

pub fn late_cleanup(req: &Req, session: &Session) -> Document {
    let segments = segments_of(req, &session.collection_slug);
    let cleans = segments.is_some_and(|(_, segments)| segments.cleans_segments());
    match cleans && session.upload(req).is_some() {
        true => document! {
            "stagingCleanupAttempts": 0,
            "stagingCleanupDueAt": iso_in(LATE),
        },
        false => document! {
            "stagingCleanupAttempts": null,
            "stagingCleanupDueAt": null,
        },
    }
}

async fn clean_late_segments(req: &Req, session: Session) -> Result<()> {
    let attempts = field("stagingCleanupAttempts");
    let is_same = match session.staging_cleanup_attempts {
        Some(count) => attempts.equals(count),
        None => Where::any_of([
            attempts.exists(false),
            field("stagingCleanupAttempts").equals(Value::Null),
        ]),
    };
    let attempt = session.staging_cleanup_attempts.unwrap_or(0) + 1;
    let conditions = [field("stagingCleanupDueAt").less_than(iso_in(0)), is_same];
    let data = document! {
        "stagingCleanupAttempts": attempt,
        "stagingCleanupDueAt": iso_in(LEASE),
    };
    let Some(session) = change_if(req, &session.id, conditions, data).await? else {
        return Ok(());
    };
    let segments = segments_of(req, &session.collection_slug);
    let cleaned = match (segments, session.upload(req)) {
        (Some((_, segments)), Some(upload)) => segments.clean_segments(upload).await,
        _ => Ok(()),
    };
    if let Err(cause) = cleaned {
        let id = &session.id;
        let text = format!("Failed to clean up staged segments of upload session {id}");
        if attempt < ATTEMPTS {
            error!("{text}. A later sweep retries: {cause:?}");
            return Ok(());
        }
        error!("{text} {attempt} times. Its staged segments stay in storage: {cause:?}");
    }
    let done = document! { "stagingCleanupDueAt": null };
    session.change(req, done).await.map(drop)
}
