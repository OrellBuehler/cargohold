use cargohold_contracts::{EntityConfig, Node, Permissions, Req, Value, json};

use crate::{
    component::{self, Props, ui},
    document::{permissions::is_permitted, state::has_versions},
    entity::components,
    nav::text,
};

fn can_read_versions(entity: &EntityConfig, permissions: &Permissions) -> bool {
    let permitted = match entity {
        EntityConfig::Collection(collection) => permissions
            .collections
            .get(&collection.slug)
            .map(|permissions| &permissions.read_versions),
        EntityConfig::Global(global) => permissions
            .globals
            .get(&global.slug)
            .map(|permissions| &permissions.read_versions),
    };
    has_versions(entity) && permitted.is_some_and(is_permitted)
}

fn default_tabs(req: &Req) -> [(&'static str, &'static str, Value); 3] {
    [
        (
            "default",
            "/",
            json!({ "href": "", "label": req.t("general:edit"), "order": 100 }),
        ),
        (
            "versions",
            "/versions",
            json!({ "href": "/versions", "label": req.t("version:versions"), "order": 300 }),
        ),
        (
            "api",
            "/api",
            json!({ "href": "/api", "label": "API", "order": 400 }),
        ),
    ]
}

pub(crate) fn tabs(req: &Req, entity: &EntityConfig, permissions: &Permissions) -> Node {
    let edit = components(entity)
        .get("views")
        .and_then(|views| views.get("edit")?.as_object());
    let own_tab = |key: &str| edit?.get(key)?.get("tab")?.as_object();
    let shown_defaults = default_tabs(req)
        .into_iter()
        .filter(|(key, ..)| *key != "versions" || can_read_versions(entity, permissions));
    let mut tabs: Vec<(bool, String, Value)> = shown_defaults
        .map(|(key, path, mut tab)| {
            if let (Some(tab), Some(own)) = (tab.as_object_mut(), own_tab(key)) {
                tab.extend(own.clone());
            }
            (key == "versions", path.into(), tab)
        })
        .collect();
    tabs.extend(edit.into_iter().flatten().filter_map(|(key, view)| {
        if ["api", "default", "livePreview", "versions"].contains(&key.as_str()) {
            return None;
        }
        let tab = view.get("tab").filter(|tab| tab.is_object())?;
        let path = view.get("path").and_then(Value::as_str);
        Some((false, path.unwrap_or_default().into(), tab.clone()))
    }));
    tabs.retain(|(.., tab)| tab.get("condition") != Some(&Value::Bool(false)));
    let order = |tab: &Value| tab.get("order").and_then(Value::as_f64);
    tabs.sort_by(|(.., a), (.., b)| {
        let of = |tab| order(tab).unwrap_or(f64::INFINITY);
        of(a).total_cmp(&of(b))
    });
    let nodes = tabs.into_iter().map(|(is_versions, path, tab)| {
        let href = tab.get("href").and_then(Value::as_str).unwrap_or_default();
        let label = text(tab.get("label"), req).unwrap_or_default();
        let own_pill = tab.get("Pill").and_then(component::parse);
        let mut link = Props::from([("href".into(), href.into())]);
        if is_versions && own_pill.is_none() && href == "/versions" {
            link.insert("ariaLabel".into(), label.as_str().into());
        }
        link.insert("label".into(), label.into());
        for key in ["isActive", "newTab"] {
            if tab.get(key).is_some_and(|flag| flag == true) {
                link.insert(key.into(), true.into());
            }
        }
        let mut pill = Node::default();
        if is_versions {
            pill = ui("VersionsPill").into();
        }
        if let Some(own) = own_pill {
            pill = component::node_or(&own, &Props::new(), pill);
        }
        if !component::is_empty(&pill) {
            link.insert("Pill".into(), pill);
        }
        let link = Node::object(link);
        match tab.get("Component").and_then(component::parse) {
            Some(own) => component::node_or(&own, &component::props([("path", path.into())]), link),
            None => link,
        }
    });
    nodes.collect()
}
