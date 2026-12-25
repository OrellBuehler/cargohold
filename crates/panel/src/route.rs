use std::sync::Arc;

use cargohold_contracts::{
    Component, Document, Id, IdType, Req, SanitizedCollection, SanitizedConfig, SanitizedGlobal,
    TemplateType, Value, json,
};
use cargohold_fields::js::{is_truthy, to_number};

use crate::{component, url::without_trailing_slash};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum View {
    Account,
    CreateFirstUser,
    Dashboard,
    Document,
    Forgot,
    Hierarchy,
    Inactivity,
    List,
    Login,
    Logout,
    Reset,
    Trash,
    Unauthorized,
    Verify,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Route {
    pub(crate) view: Option<View>,
    pub(crate) custom: Option<Component>,
    pub(crate) view_type: String,
    pub(crate) sub_view: Option<&'static str>,
    pub(crate) template: Option<TemplateType>,
    pub(crate) class_name: Option<String>,
    pub(crate) actions: Vec<Value>,
    pub(crate) collection: Option<Arc<SanitizedCollection>>,
    pub(crate) global: Option<Arc<SanitizedGlobal>>,
    pub(crate) id: Option<Id>,
    pub(crate) version_id: Option<Id>,
    pub(crate) token: Option<String>,
}

impl Route {
    pub(crate) fn is_missing(&self) -> bool {
        self.view.is_none() && self.custom.is_none()
    }

    pub(crate) fn params(&self, segments: &[String]) -> Document {
        let slug = |text: &String| Value::from(text.as_str());
        let collection = match (&self.collection, self.view) {
            (Some(collection), _) => Some(slug(&collection.slug)),
            (None, Some(View::Verify)) => segments.first().map(slug),
            _ => None,
        };
        let params = [
            ("collection", collection),
            (
                "global",
                self.global.as_ref().map(|global| slug(&global.slug)),
            ),
            ("id", self.id.clone().map(Value::from)),
            ("token", self.token.as_ref().map(slug)),
            ("versionID", self.version_id.clone().map(Value::from)),
        ];
        params
            .into_iter()
            .filter_map(|(key, value)| Some((key.into(), value?)))
            .collect()
    }
}

pub(crate) struct CustomView<'a> {
    pub(crate) key: &'a str,
    pub(crate) config: &'a Value,
}

impl CustomView<'_> {
    fn component(&self) -> Option<Component> {
        component::parse(self.config.get("Component")?)
    }
}

fn matches(pattern: &str, route: &str, exact: bool, options: Option<&Value>) -> bool {
    if pattern.is_empty() {
        return false;
    }
    let flag = |name: &str| is_truthy(options.and_then(|options| options.get(name)));
    let is_strict = flag("strict");
    let route = if is_strict {
        route
    } else {
        without_trailing_slash(route)
    };
    let is_sensitive = flag("sensitive");
    if cargohold_http::path_params(pattern, route).is_some()
        && (!is_sensitive || pattern.contains([':', '(']) || pattern == route)
        && !(is_strict && route.ends_with('/') != pattern.ends_with('/'))
    {
        return true;
    }
    let pattern = if is_strict {
        pattern
    } else {
        without_trailing_slash(pattern)
    };
    if exact {
        return route == pattern;
    }
    route
        .strip_prefix(pattern)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn without_admin<'a>(config: &SanitizedConfig, route: &'a str) -> &'a str {
    match config.routes.admin.as_str() {
        "/" => route,
        admin => route.strip_prefix(admin).unwrap_or(route),
    }
}

pub(crate) fn custom_view<'a>(config: &'a SanitizedConfig, route: &str) -> Option<CustomView<'a>> {
    let route = without_admin(config, route);
    let views = config.admin.components.get("views")?.as_object()?;
    views.iter().find_map(|(key, view)| {
        let path = view.get("path")?.as_str()?;
        let is_exact = is_truthy(view.get("exact"));
        matches(path, route, is_exact, Some(view)).then_some(CustomView { key, config: view })
    })
}

fn entity_view<'a>(
    config: &SanitizedConfig,
    views: Option<&'a Value>,
    base: &str,
    route: &str,
) -> Option<CustomView<'a>> {
    let route = without_admin(config, route);
    views?.as_object()?.iter().find_map(|(key, view)| {
        if key == "edit" || key == "list" {
            return None;
        }
        let path = view.get("path")?.as_str()?;
        view.get("Component")?;
        let is_exact = is_truthy(view.get("exact"));
        let path = format!("{base}{path}");
        matches(&path, route, is_exact, Some(view)).then_some(CustomView { key, config: view })
    })
}

pub(crate) fn edit_view<'a>(
    config: &SanitizedConfig,
    views: Option<&'a Value>,
    base: &str,
    route: &str,
) -> Option<CustomView<'a>> {
    let route = without_admin(config, route);
    views?
        .get("edit")?
        .as_object()?
        .iter()
        .find_map(|(key, view)| {
            let path = format!("{base}{}", view.get("path")?.as_str()?);
            let is_match = matches(&path, route, true, None) && view.get("Component").is_some();
            is_match.then_some(CustomView { key, config: view })
        })
}

pub(crate) fn is_public(config: &SanitizedConfig, route: &str) -> bool {
    let route = without_admin(config, route);
    let segments: Vec<_> = route.split('/').filter(|part| !part.is_empty()).collect();
    if let [slug, "verify", _] = segments[..]
        && config
            .collection(slug)
            .is_some_and(|collection| collection.auth.is_enabled())
    {
        return true;
    }
    let routes = &config.admin.routes;
    [
        &routes.create_first_user,
        &routes.forgot,
        &routes.login,
        &routes.logout,
        &routes.inactivity,
        &routes.unauthorized,
        &routes.reset,
    ]
    .iter()
    .any(|public| route.starts_with(public.as_str()))
}

pub(crate) fn is_custom(config: &SanitizedConfig, route: &str) -> bool {
    let route = without_admin(config, route);
    let views = config
        .admin
        .components
        .get("views")
        .and_then(Value::as_object);
    views.into_iter().flatten().any(|(_, view)| {
        let path = view.get("path").and_then(Value::as_str).unwrap_or_default();
        if is_truthy(view.get("exact")) {
            return route == path;
        }
        !path.is_empty()
            && path != "/"
            && route
                .strip_prefix(path)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

fn own_route<'a>(config: &SanitizedConfig, segment: &'a str) -> Option<(View, &'static str)> {
    let routes = &config.admin.routes;
    let segment: &'a str = segment;
    [
        (&routes.account, View::Account, "account"),
        (
            &routes.create_first_user,
            View::CreateFirstUser,
            "createFirstUser",
        ),
        (&routes.forgot, View::Forgot, "forgot"),
        (&routes.inactivity, View::Inactivity, "inactivity"),
        (&routes.login, View::Login, "login"),
        (&routes.logout, View::Logout, "logout"),
        (&routes.unauthorized, View::Unauthorized, "unauthorized"),
    ]
    .into_iter()
    .find(|(route, ..)| route.trim_start_matches('/').eq_ignore_ascii_case(segment))
    .map(|(_, view, key)| (view, key))
}

fn class_name(view: View) -> Option<&'static str> {
    match view {
        View::Account => Some("account"),
        View::Forgot => Some("forgot-password"),
        View::Login => Some("login"),
        _ => None,
    }
}

fn actions(value: Option<&Value>) -> Vec<Value> {
    let actions = value.and_then(|view| view.get("actions"));
    actions
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn edit_actions(components: &Document, sub_view: &str) -> Vec<Value> {
    let edit = components.get("views").and_then(|views| views.get("edit"));
    let Some(edit) = edit else {
        return Vec::new();
    };
    let key = if edit.get("root").is_some() {
        "root"
    } else {
        sub_view
    };
    actions(edit.get(key))
}

fn document_view(tab: Option<&String>, version: Option<&String>) -> (&'static str, &'static str) {
    match (tab.map(String::as_str), version) {
        (Some("versions"), Some(_)) => ("version", "version"),
        (Some("versions"), None) => ("versions", "document"),
        (Some("api"), None) => ("api", "document"),
        _ => ("default", "document"),
    }
}

pub(crate) fn parse_id(req: &Req, collection: Option<&SanitizedCollection>, id: &str) -> Id {
    let custom = collection.and_then(|collection| collection.custom_id_type);
    let is_number = custom.unwrap_or_else(|| req.cms.db.default_id_type()) == IdType::Number;
    if is_number && !id.trim().is_empty() {
        let number = to_number(&json!(id));
        if number.fract() == 0.0 {
            return Id::Number(number as i64);
        }
    }
    id.into()
}

pub(crate) fn find(
    req: &Req,
    route: &str,
    segments: &[String],
    params: &Document,
    preferences: Option<&Value>,
) -> Route {
    let config = &req.cms.config;
    let entity = |name: &str| match segments {
        [group, slug, ..] if group == name => Some(slug.as_str()),
        _ => None,
    };
    let mut found = Route {
        collection: entity("collections").and_then(|slug| config.collection(slug).cloned()),
        global: entity("globals").and_then(|slug| config.global(slug).cloned()),
        ..Route::default()
    };
    let admin_components = &config.admin.components;
    let own_actions = admin_components.get("actions").and_then(Value::as_array);
    found.actions = own_actions.cloned().unwrap_or_default();
    let is_collection = found.collection.is_some();
    match segments {
        [] => found.set(View::Dashboard, "dashboard", Some("dashboard")),
        [segment] => {
            let own = own_route(config, segment);
            let views = admin_components.get("views");
            let by_key = own.and_then(|(_, key)| views?.get(key)?.get("Component"));
            let custom = by_key
                .and_then(component::parse)
                .or_else(|| custom_view(config, route)?.component());
            if let Some((view, key)) = own {
                let class = class_name(view);
                let fallback = custom.is_some().then_some(key);
                found.set(view, key, class.or(fallback));
                if view != View::Account {
                    found.template = Some(TemplateType::Minimal);
                }
            }
            found.custom = custom;
        }
        [first, token] if format!("/{first}") == config.admin.routes.reset => {
            found.set(View::Reset, "reset", None);
            found.template = Some(TemplateType::Minimal);
            found.token = Some(token.clone());
        }
        [_, slug] if is_collection => {
            let collection = found.collection.clone();
            let has_hierarchy =
                collection.is_some_and(|collection| collection.hierarchy.is_enabled());
            let view = params.get("view").filter(|view| is_truthy(Some(view)));
            let view = view.or_else(|| preferences?.get("listViewType"));
            if has_hierarchy && view.is_some_and(|view| view == "hierarchy") {
                found.set(View::Hierarchy, "hierarchy", None);
                found.class_name = Some(format!("{slug}-hierarchy"));
            } else {
                found.set(View::List, "list", None);
                found.class_name = Some(format!("{slug}-list"));
            }
            found.add_list_actions();
        }
        [_, _] if found.global.is_some() => {
            found.set(View::Document, "document", Some("global-edit"));
            let edit = found.global.as_ref().and_then(|global| {
                let views = global.admin.components.get("views")?;
                Some(actions(views.get("edit")?.get("default")))
            });
            found.actions.extend(edit.unwrap_or_default());
        }
        [_, _] => {}
        [_, verify, token, ..] if verify == "verify" => {
            found.set(View::Verify, "verify", Some("verify"));
            found.template = Some(TemplateType::Minimal);
            found.token = Some(token.clone());
        }
        [group, slug, rest @ ..] => {
            let views = match (&found.collection, &found.global) {
                (Some(collection), _) => collection.admin.components.get("views").cloned(),
                (None, Some(global)) => global.admin.components.get("views").cloned(),
                (None, None) => None,
            };
            let base = format!("/{group}/{slug}");
            let is_trash = is_collection && rest[0] == "trash";
            let custom = (!is_trash)
                .then(|| entity_view(config, views.as_ref(), &base, route))
                .flatten()
                .and_then(|view| Some((view.key.to_owned(), view.component()?)));
            if is_trash && rest.len() == 1 {
                found.set(View::Trash, "trash", None);
                found.class_name = Some(format!("{slug}-trash"));
                found.add_list_actions();
            } else if let Some((key, custom)) = custom {
                let kind = if is_collection {
                    "collection"
                } else {
                    "global"
                };
                found.custom = Some(custom);
                found.template = Some(TemplateType::Default);
                found.class_name = Some(format!("{kind}-{key}"));
                found.view_type = key;
            } else if is_collection || found.global.is_some() {
                let (id, rest) = match (is_collection, is_trash) {
                    (true, true) => (rest.get(1), &rest[2..]),
                    (true, false) => (rest.first(), &rest[1..]),
                    _ => (None, rest),
                };
                let id = id.filter(|id| is_trash || *id != "create");
                let collection = found.collection.clone();
                let parse = |id: &String| parse_id(req, collection.as_deref(), id);
                found.id = id.map(parse);
                found.version_id = rest.get(1).map(parse);
                let (sub_view, view_type) = document_view(rest.first(), rest.get(1));
                let class = if is_collection {
                    "collection-default-edit"
                } else {
                    "global-edit"
                };
                found.set(View::Document, view_type, Some(class));
                found.sub_view = Some(sub_view);
                let components = match (&found.collection, &found.global) {
                    (Some(collection), _) => &collection.admin.components,
                    (None, Some(global)) => &global.admin.components,
                    (None, None) => admin_components,
                };
                let actions = edit_actions(components, sub_view);
                found.actions.extend(actions);
            }
        }
    }
    if found.is_missing() {
        found.custom = custom_view(config, route).and_then(|view| view.component());
    }
    found.actions.reverse();
    found
}

impl Route {
    fn set(&mut self, view: View, view_type: &str, class_name: Option<&str>) {
        self.view = Some(view);
        self.view_type = view_type.into();
        self.class_name = class_name.map(str::to_owned);
        self.template = Some(TemplateType::Default);
    }

    fn add_list_actions(&mut self) {
        let list = self.collection.as_ref().and_then(|collection| {
            let views = collection.admin.components.get("views")?;
            Some(actions(views.get("list")))
        });
        self.actions.extend(list.unwrap_or_default());
    }
}
