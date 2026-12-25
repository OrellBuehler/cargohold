use std::collections::HashSet;

use cargohold_contracts::{
    Document, EntityConfig, FindVersions, Id, Req, SanitizedCollection, Select, Value, Where,
    field, json,
};
use std::sync::Arc;
use tracing::error;

use crate::entity::has_drafts;

pub(crate) async fn add(req: &Req, collection: &Arc<SanitizedCollection>, docs: &mut [Document]) {
    let status = |doc: &Document| {
        doc.get("_status")
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let drafts: Vec<Id> = docs
        .iter()
        .filter(|doc| status(doc).as_deref() == Some("draft"))
        .filter_map(|doc| doc.get("id").and_then(Id::from_value))
        .collect();
    if drafts.is_empty() || !has_drafts(&EntityConfig::Collection(collection.clone())) {
        return;
    }
    let find = FindVersions::new(collection.slug.as_str())
        .depth(0)
        .limit(0)
        .pagination(false)
        .select(Select::include(["parent"]))
        .filter(Where::all_of([
            field("parent").is_in(json!(drafts)),
            field("version._status").equals("published"),
        ]));
    let versions = &req.cms.operations.versions;
    let published = match versions.find_versions(req.clone(), find).await {
        Ok(found) => found.docs,
        Err(error) => {
            let slug = &collection.slug;
            error!("Error checking version status for collection {slug}: {error}");
            return;
        }
    };
    let id_text = |doc: &Document, key: &str| Some(Id::from_value(doc.get(key)?)?.to_string());
    let published: HashSet<String> = published
        .iter()
        .filter_map(|version| id_text(version, "parent"))
        .collect();
    for doc in docs {
        let status = status(doc);
        let is_changed = status.as_deref() == Some("draft")
            && id_text(doc, "id").is_some_and(|id| published.contains(&id));
        let shown = if is_changed {
            "changed".into()
        } else {
            json!(status)
        };
        doc.insert("_displayStatus".into(), shown);
    }
}
