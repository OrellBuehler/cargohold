use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cargohold_contracts::{
    Document, DocumentLocks, EntityConfig, Find, FindById, FindGlobal, Id, LockedState, Req,
    Result, Select, StaleDataState, Toggle, Value, Where, db,
    db::DbContext,
    document, field, js_date_string, json, now_iso,
};

use crate::entity::has_drafts;

pub(crate) const LOCKS: &str = "payload-locked-documents";

pub(crate) fn lock_duration(entity: &EntityConfig) -> Duration {
    let locks = match entity {
        EntityConfig::Collection(collection) => &collection.lock_documents,
        EntityConfig::Global(global) => &global.lock_documents,
    };
    let locks = match locks {
        Toggle::Enabled(locks) => *locks,
        _ => DocumentLocks::default(),
    };
    Duration::from_secs(u64::try_from(locks.duration).unwrap_or_default())
}

pub(crate) fn before_now(duration: Duration) -> String {
    let time = SystemTime::now() - duration;
    let time = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    js_date_string(i64::try_from(time.as_millis()).unwrap_or(i64::MAX))
}

fn context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

fn locks_of(entity: &EntityConfig) -> Where {
    match entity {
        EntityConfig::Collection(collection) => {
            field("document.relationTo").equals(collection.slug.as_str())
        }
        EntityConfig::Global(global) => field("globalSlug").equals(global.slug.as_str()),
    }
}

pub(crate) async fn lock(
    req: &Req,
    entity: &EntityConfig,
    id: Option<&Id>,
    update_last_edited: bool,
) -> Result<Option<LockedState>> {
    if req.cms.config.collection(LOCKS).is_none() {
        return Ok(None);
    }
    let own = match (entity, id) {
        (EntityConfig::Global(_), _) => locks_of(entity),
        (EntityConfig::Collection(_), Some(id)) => {
            Where::all_of([locks_of(entity), field("document.value").equals(id.clone())])
        }
        (EntityConfig::Collection(_), None) => return Ok(None),
    };
    let expiry = before_now(lock_duration(entity));
    let find = Find::new(LOCKS)
        .depth(1)
        .limit(1)
        .pagination(false)
        .filter(Where::all_of([
            own,
            field("updatedAt").greater_than(expiry.as_str()),
        ]));
    let found = req.cms.operations.read.find(req.clone(), find).await?;
    if let Some(lock) = found.docs.into_iter().next() {
        let owner = lock.get("user").and_then(|user| user.get("value")).cloned();
        let owner_id = owner.as_ref().map(|owner| owner.get("id").unwrap_or(owner));
        let is_owner = req
            .user
            .as_ref()
            .is_some_and(|user| owner_id.is_some() && owner_id == user.get("id"));
        if update_last_edited
            && is_owner
            && let Some(id) = lock.get("id").and_then(Id::from_value)
        {
            let update = db::UpdateOne::new(LOCKS, Document::new())
                .id(id)
                .returning(false);
            req.cms.db.update_one(&context(req), update).await?;
        }
        let edited = lock.get("updatedAt").and_then(Value::as_str);
        return Ok(Some(LockedState {
            is_locked: true,
            last_edited_at: edited.unwrap_or_default().into(),
            user: owner,
        }));
    }
    let Some(user) = &req.user else {
        return Ok(None);
    };
    let expired = Where::all_of([
        locks_of(entity),
        field("updatedAt").less_than(expiry.as_str()),
    ]);
    let delete = db::DeleteMany::new(LOCKS).filter(expired);
    req.cms.db.delete_many(&context(req), delete).await?;
    let mut data = document! {
        "user": { "relationTo": user.collection(), "value": user.get("id") },
    };
    match entity {
        EntityConfig::Collection(collection) => {
            let document = json!({ "relationTo": collection.slug, "value": id });
            data.insert("document".into(), document);
        }
        EntityConfig::Global(global) => {
            data.insert("globalSlug".into(), global.slug.as_str().into());
        }
    }
    let create = db::Create::new(LOCKS, data).returning(false);
    req.cms.db.create(&context(req), create).await?;
    Ok(Some(LockedState {
        is_locked: true,
        last_edited_at: now_iso(),
        user: Some(json!(user)),
    }))
}

pub(crate) async fn stale_data(
    req: &Req,
    entity: &EntityConfig,
    id: Option<&Id>,
    original: &str,
) -> Option<StaleDataState> {
    let select = Select::include(["updatedAt"]);
    let operations = &req.cms.operations;
    let current = match (entity, id) {
        (EntityConfig::Collection(collection), Some(id)) => {
            let find = FindById::new(collection.slug.as_str(), id.clone())
                .depth(0)
                .draft(has_drafts(entity))
                .select(select);
            operations.read.find_by_id(req.clone(), find).await
        }
        (EntityConfig::Global(global), _) => {
            let find = FindGlobal::new(global.slug.as_str())
                .depth(0)
                .draft(has_drafts(entity))
                .select(select);
            operations.globals.find_global(req.clone(), find).await
        }
        (EntityConfig::Collection(_), None) => return None,
    };
    let current = current.unwrap_or_else(|error| {
        tracing::error!("Error checking for stale data: {error}");
        None
    });
    let updated = current.and_then(|doc| Some(doc.get("updatedAt")?.as_str()?.to_owned()));
    let current_updated_at = updated.unwrap_or_else(|| original.into());
    Some(StaleDataState {
        is_stale: current_updated_at != original,
        current_updated_at,
    })
}
