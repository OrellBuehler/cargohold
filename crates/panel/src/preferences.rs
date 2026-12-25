use std::collections::HashMap;

use cargohold_contracts::{
    Req, Result, User, Value, Where,
    db::{DbContext, Find, Upsert},
    field, json,
};

const SLUG: &str = "payload-preferences";

pub(crate) const DASHBOARD_LAYOUT: &str = "dashboard-layout";
pub(crate) const HELP_TOOLTIPS: &str = "showHelpTooltips";
pub(crate) const LOCALE: &str = "locale";
pub(crate) const NAV: &str = "nav";
pub(crate) const NAV_ACTIVE_TAB: &str = "nav-sidebar-active-tab";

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
