use std::collections::HashSet;

use cargohold_contracts::{
    Document, DocumentExt, DocumentLocks, Id, Req, Result, SanitizedCollection, Toggle, Value,
    Where,
    db::{DeleteMany, Find},
    field, js_date_string,
};

use crate::db_context;

const LOCKS: &str = "payload-locked-documents";

fn filter(collection: &SanitizedCollection, ids: &[Id]) -> Where {
    let ids: Vec<Value> = ids.iter().cloned().map(Value::from).collect();
    field("document.relationTo")
        .equals(collection.slug.as_str())
        .and(field("document.value").is_in(ids))
}

fn is_available(req: &Req, collection: &SanitizedCollection) -> bool {
    req.cms.config.collection(LOCKS).is_some() && !collection.lock_documents.is_disabled()
}

pub(crate) async fn locked_ids(
    req: &Req,
    collection: &SanitizedCollection,
    ids: &[Id],
    override_lock: bool,
) -> Result<HashSet<String>> {
    if override_lock || ids.is_empty() || !is_available(req, collection) {
        return Ok(HashSet::new());
    }
    let args = Find::new(LOCKS)
        .pagination(false)
        .sort("-updatedAt")
        .filter(filter(collection, ids));
    let locks = req
        .cms
        .db
        .find_document_locks(&db_context(req), args)
        .await?;
    let duration = match &collection.lock_documents {
        Toggle::Enabled(locks) => locks.duration,
        _ => DocumentLocks::default().duration,
    };
    let oldest = js_date_string(now_milliseconds() - duration * 1000);
    let user = req.user.as_ref().and_then(|user| user.id());
    Ok(newest_of_others(&locks.docs, &oldest, user.as_ref()))
}

fn newest_of_others(locks: &[Document], oldest: &str, user: Option<&Id>) -> HashSet<String> {
    let mut seen = HashSet::new();
    let mut locked = HashSet::new();
    for lock in locks {
        let Some(id) = lock.at("document.value").and_then(Id::from_value) else {
            continue;
        };
        if !seen.insert(id.to_string()) {
            continue;
        }
        let owner = lock.at("user.value").and_then(Id::from_value);
        let is_valid = lock.text("updatedAt").is_some_and(|time| time >= oldest);
        if owner.as_ref() != user && is_valid {
            locked.insert(id.to_string());
        }
    }
    locked
}

pub(crate) async fn delete_locks(
    req: &Req,
    collection: &SanitizedCollection,
    ids: &[Id],
) -> Result<()> {
    if ids.is_empty() || !is_available(req, collection) {
        return Ok(());
    }
    let args = DeleteMany::new(LOCKS).filter(filter(collection, ids));
    req.cms.db.delete_many(&db_context(req), args).await
}

pub(crate) fn now_milliseconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|now| i64::try_from(now.as_millis()).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::document;

    use super::*;

    #[test]
    fn only_the_newest_lock_of_another_user_counts() {
        let lock = |id: i64, user: i64, time: &str| {
            document! {
                "document": { "relationTo": "posts", "value": id },
                "user": { "relationTo": "users", "value": user },
                "updatedAt": format!("2026-01-01T00:{time}:00.000Z"),
            }
        };
        let locks = [
            lock(1, 7, "30"),
            lock(1, 8, "20"),
            lock(2, 8, "30"),
            lock(3, 8, "05"),
        ];
        let locked = |user: Option<i64>| {
            let user = user.map(Id::from);
            let oldest = "2026-01-01T00:10:00.000Z";
            let mut ids: Vec<_> = newest_of_others(&locks, oldest, user.as_ref())
                .into_iter()
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(locked(Some(7)), ["2"]);
        assert_eq!(locked(Some(8)), ["1"]);
        assert_eq!(locked(None), ["1", "2"]);
    }
}
