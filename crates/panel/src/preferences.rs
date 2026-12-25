use std::collections::HashMap;

use cargohold_contracts::{
    Id, Req, Result, User, Value, Where,
    db::{DbContext, Find, Upsert},
    field, json, now_iso,
};

const SLUG: &str = "payload-preferences";

pub(crate) const DASHBOARD_LAYOUT: &str = "dashboard-layout";
pub(crate) const HIERARCHY_TREE: &str = "hierarchy-tree";
pub(crate) const HELP_TOOLTIPS: &str = "showHelpTooltips";
pub(crate) const LOCALE: &str = "locale";
pub(crate) const NAV: &str = "nav";
pub(crate) const NAV_ACTIVE_TAB: &str = "nav-sidebar-active-tab";
pub(crate) const PINNED: &str = "pinned-documents";
pub(crate) const RECENTLY_VIEWED: &str = "recently-viewed";

fn context(req: &Req) -> DbContext {
    DbContext {
        transaction: None,
        i18n: req.i18n.clone(),
    }
}

fn owned_by(user: &User, keys: Where) -> Where {
    let id = user.get("id").cloned().unwrap_or_default();
    Where::all_of([
        keys,
        field("user.value").equals(id),
        field("user.relationTo").equals(user.collection()),
    ])
}

pub(crate) async fn load(req: &Req, keys: &[&str]) -> Result<HashMap<String, Value>> {
    let Some(user) = &req.user else {
        return Ok(HashMap::new());
    };
    let find = Find::new(SLUG)
        .pagination(false)
        .sort("updatedAt")
        .filter(owned_by(user, field("key").is_in(json!(keys))));
    let found = req.cms.db.find(&context(req), find).await?;
    Ok(found
        .docs
        .into_iter()
        .filter_map(|mut preference| {
            let key = preference.get("key")?.as_str()?.to_owned();
            Some((key, preference.shift_remove("value")?))
        })
        .collect())
}

pub(crate) async fn get(req: &Req, key: &str) -> Result<Option<Value>> {
    Ok(load(req, &[key]).await?.remove(key))
}

pub(crate) async fn set(req: &Req, key: &str, value: Value) -> Result<()> {
    let Some(user) = &req.user else {
        return Ok(());
    };
    let data = json!({
        "key": key,
        "user": { "relationTo": user.collection(), "value": user.get("id") },
        "value": value,
    });
    let Value::Object(data) = data else {
        return Ok(());
    };
    let upsert = Upsert::new(SLUG, data)
        .returning(false)
        .filter(owned_by(user, field("key").equals(key)));
    req.cms.db.upsert(&context(req), upsert).await?;
    Ok(())
}

pub(crate) async fn merge(req: &Req, key: &str, incoming: Value) -> Result<Value> {
    let Some(existing) = get(req, key).await? else {
        set(req, key, incoming.clone()).await?;
        return Ok(incoming);
    };
    let merged = match (&existing, incoming) {
        (Value::Object(existing), Value::Object(incoming)) => {
            let mut merged = existing.clone();
            merged.extend(incoming);
            Value::Object(merged)
        }
        (_, incoming) => incoming,
    };
    if merged != existing {
        set(req, key, merged.clone()).await?;
    }
    Ok(merged)
}

pub(crate) async fn record_viewed(req: &Req, collection: &str, id: &Id) {
    const MAX: usize = 20;
    let record = async {
        let existing = get(req, RECENTLY_VIEWED).await?;
        let mut items = vec![json!({
            "id": id,
            "collectionSlug": collection,
            "viewedAt": now_iso(),
        })];
        let previous = existing
            .as_ref()
            .and_then(|value| value.get("items")?.as_array());
        let id = id.to_string();
        let others = previous.into_iter().flatten().filter(|item| {
            let is_same = item
                .get("collectionSlug")
                .is_some_and(|slug| slug == collection)
                && item
                    .get("id")
                    .and_then(Id::from_value)
                    .is_some_and(|other| other.to_string() == id);
            !is_same
        });
        items.extend(others.take(MAX - 1).cloned());
        set(req, RECENTLY_VIEWED, json!({ "items": items })).await
    };
    if let Err(error) = record.await {
        tracing::error!("Failed to record recently viewed document \"{collection}\": {error}");
    }
}
