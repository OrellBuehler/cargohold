use std::time::{SystemTime, UNIX_EPOCH};

use cargohold_contracts::{
    Document, DocumentExt, DocumentLocks, Error, Find, Id, Req, Result, Toggle, Value, Where, db,
    field, js_date_string,
};

use super::{Global, db_context};

const LOCKS: &str = "payload-locked-documents";

fn oldest_valid(global: &Global) -> String {
    let duration = match &global.lock_documents {
        Toggle::Enabled(locks) => locks.duration,
        _ => DocumentLocks::default().duration,
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let now = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    js_date_string(now - duration * 1000)
}

fn of_global(global: &Global) -> Where {
    field("globalSlug").equals(global.slug.as_str())
}

pub(super) async fn add_lock_status(req: &Req, global: &Global, doc: &mut Document) {
    if req.cms.config.collection(LOCKS).is_none() {
        return;
    }
    let valid = field("updatedAt").greater_than(oldest_valid(global));
    let args = Find::new(LOCKS)
        .depth(1)
        .limit(1)
        .pagination(false)
        .filter(of_global(global).and(valid));
    let found = req.cms.operations.read.find(req.clone(), args).await;
    let lock = found.ok().and_then(|page| page.docs.into_iter().next());
    let editor = lock.as_ref().and_then(|lock| lock.at("user.value"));
    let editor = editor.cloned().unwrap_or(Value::Null);
    doc.insert("_isLocked".into(), lock.is_some().into());
    doc.insert("_userEditing".into(), editor);
}

pub(super) async fn take_lock(req: &Req, global: &Global, override_lock: bool) -> Result<()> {
    if req.cms.config.collection(LOCKS).is_none() || global.lock_documents.is_disabled() {
        return Ok(());
    }
    let ctx = db_context(req);
    if !override_lock {
        let args = db::Find::new(LOCKS)
            .limit(1)
            .pagination(false)
            .sort("-updatedAt")
            .filter(of_global(global));
        let locks = req.cms.db.find_document_locks(&ctx, args).await?;
        let user = req.user.as_ref().and_then(|user| user.id());
        let is_locked = locks.docs.first().is_some_and(|lock| {
            let owner = lock.at("user.value").and_then(Id::from_value);
            let updated_at = lock.text("updatedAt").unwrap_or_default();
            owner != user && updated_at >= oldest_valid(global).as_str()
        });
        if is_locked {
            return Err(Error::locked(format!(
                "Global with slug \"{}\" is currently locked by another user and cannot be updated.",
                global.slug
            )));
        }
    }
    let args = db::DeleteMany::new(LOCKS).filter(of_global(global));
    req.cms.db.delete_many(&ctx, args).await
}
