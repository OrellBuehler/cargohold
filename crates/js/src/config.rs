use std::sync::{Arc, OnceLock, PoisonError, RwLock, Weak};

use cargohold_contracts::{SanitizedConfig, Value, json};
use serde::Serialize;

struct Listed {
    config: Value,
    by_slug: OnceLock<Value>,
}

static KNOWN: RwLock<Vec<(Weak<SanitizedConfig>, &Listed)>> = RwLock::new(Vec::new());

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(object) => {
            let parts = object.into_iter().filter(|(_, value)| !value.is_null());
            let parts = parts.map(|(key, value)| (key, without_nulls(value)));
            Value::Object(parts.collect())
        }
        Value::Array(items) => items.into_iter().map(without_nulls).collect(),
        value => value,
    }
}

fn listed(config: &Arc<SanitizedConfig>) -> &'static Listed {
    let known = KNOWN.read().unwrap_or_else(PoisonError::into_inner);
    let is_own = |own: &Weak<SanitizedConfig>| own.as_ptr() == Arc::as_ptr(config);
    if let Some((_, listed)) = known.iter().find(|(own, _)| is_own(own)) {
        return listed;
    }
    drop(known);
    let config_value = json!({
        "collections": config.collections,
        "globals": config.globals,
    });
    let listed = Box::leak(Box::new(Listed {
        config: without_nulls(config_value),
        by_slug: OnceLock::new(),
    }));
    let mut known = KNOWN.write().unwrap_or_else(PoisonError::into_inner);
    known.push((Arc::downgrade(config), listed));
    listed
}

pub fn part_of(part: &impl Serialize) -> Option<Value> {
    let value = serde_json::to_value(part).ok()?;
    (!value.is_null()).then(|| without_nulls(value))
}

pub fn listed_collections(config: &Arc<SanitizedConfig>) -> Option<&'static Value> {
    listed(config).config.get("collections")
}

pub fn listed_globals(config: &Arc<SanitizedConfig>) -> Option<&'static Value> {
    listed(config).config.get("globals")
}

pub fn collections_by_slug(config: &Arc<SanitizedConfig>) -> Option<&'static Value> {
    let listed = listed(config);
    Some(listed.by_slug.get_or_init(|| {
        let collections = listed.config["collections"].as_array();
        let collections = collections.into_iter().flatten().map(|collection| {
            let slug = collection["slug"].as_str().unwrap_or_default();
            let mut own = json!({ "config": collection });
            if let Some(kind) = collection.get("customIDType") {
                own["customIDType"] = kind.clone();
            }
            (slug.to_owned(), own)
        });
        Value::Object(collections.collect())
    }))
}
