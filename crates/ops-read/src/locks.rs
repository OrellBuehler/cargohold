use std::time::{SystemTime, UNIX_EPOCH};

use cargohold_contracts::{
    Document, DocumentExt, DocumentLocks, Find, Req, SanitizedCollection, Toggle, Value, field,
    js_date_string,
};

const LOCKS: &str = "payload-locked-documents";

pub(crate) async fn add_lock_status(
    req: &Req,
    collection: &SanitizedCollection,
    docs: &mut [Document],
    limit: i64,
) {
    if docs.is_empty() || req.cms.config.collection(LOCKS).is_none() {
        return;
    }
    let locks = find_locks(req, collection, docs, limit).await;
    for doc in docs {
        let lock = locks
            .iter()
            .find(|lock| lock.at("document.value") == doc.get("id"));
        let editor = lock.and_then(|lock| lock.at("user.value"));
        doc.insert(
            "_userEditing".into(),
            editor.cloned().unwrap_or(Value::Null),
        );
        doc.insert("_isLocked".into(), lock.is_some().into());
    }
}

async fn find_locks(
    req: &Req,
    collection: &SanitizedCollection,
    docs: &[Document],
    limit: i64,
) -> Vec<Document> {
    let duration = match &collection.lock_documents {
        Toggle::Enabled(locks) => locks.duration,
        _ => DocumentLocks::default().duration,
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|now| i64::try_from(now.as_millis()).ok())
        .unwrap_or_default();
    let ids: Vec<Value> = docs
        .iter()
        .filter_map(|doc| doc.get("id").cloned())
        .collect();
    let filter = field("document.relationTo")
        .equals(collection.slug.as_str())
        .and(field("document.value").is_in(ids))
        .and(field("updatedAt").greater_than(js_date_string(now - duration * 1000)));
    let args = Find::new(LOCKS)
        .depth(1)
        .limit(limit)
        .pagination(false)
        .filter(filter);
    match req.cms.operations.read.find(req.clone(), args).await {
        Ok(page) => page.docs,
        Err(_) => Vec::new(),
    }
}
