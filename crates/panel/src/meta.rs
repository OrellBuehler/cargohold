use cargohold_contracts::{Document, EntityConfig, I18n, Label, Req, Value, document, json};

use crate::{
    client_config::object,
    route::{Route, View, custom_view, edit_view},
    url::{self, query_string},
};

const DESCRIPTION: &str = "Payload is a headless CMS and application framework built with TypeScript, Node.js, and React.";

pub(crate) fn page(req: &Req, route: &Route, current: &str, segments: &[String]) -> Document {
    let config = &req.cms.config;
    let admin = object(&config.admin.meta);
    let t = |key: &str| req.t(key);
    let simple = |title: &str, keywords: &str, description: &str| {
        let mut meta =
            document! { "title": t(title), "keywords": t(keywords), "description": t(description) };
        meta.extend(admin.clone());
        format(req, meta)
    };
    let entity = match (&route.collection, &route.global) {
        (Some(collection), _) => Some(EntityConfig::Collection(collection.clone())),
        (None, Some(global)) => Some(EntityConfig::Global(global.clone())),
        (None, None) => None,
    };
    let own_view = segments.first().map(String::as_str);
    match route.view {
        Some(View::Dashboard) => {
            let mut meta = document! { "title": t("general:dashboard") };
            let mut graph = meta.clone();
            graph.extend(graph_of(&admin));
            meta.extend(admin);
            meta.insert("openGraph".into(), graph.into());
            format(req, meta)
        }
        Some(View::Account) if own_view == Some("account") => simple(
            "authentication:account",
            "authentication:account",
            "authentication:accountOfCurrentUser",
        ),
        Some(View::CreateFirstUser) if own_view == Some("create-first-user") => simple(
            "authentication:createFirstUser",
            "general:create",
            "authentication:createFirstUser",
        ),
        Some(View::Forgot) if own_view == Some("forgot") => simple(
            "authentication:forgotPassword",
            "authentication:forgotPassword",
            "authentication:forgotPassword",
        ),
        Some(View::Login) if own_view == Some("login") => simple(
            "authentication:login",
            "authentication:login",
            "authentication:login",
        ),
        Some(View::Logout | View::Inactivity | View::Unauthorized)
            if ["logout", "logout-inactivity", "unauthorized"]
                .contains(&own_view.unwrap_or_default()) =>
        {
            simple(
                "error:unauthorized",
                "error:unauthorized",
                "error:unauthorized",
            )
        }
        Some(View::Reset) => simple(
            "authentication:resetPassword",
            "authentication:resetPassword",
            "authentication:resetPassword",
        ),
        Some(View::Verify) => simple(
            "authentication:verify",
            "authentication:verify",
            "authentication:verifyUser",
        ),
        Some(View::List | View::Hierarchy | View::Trash) => {
            let mut meta = admin;
            let mut title = String::new();
            if let Some(EntityConfig::Collection(collection)) = &entity {
                let labels = collection.labels.as_ref();
                title = label(labels.map(|labels| &labels.plural), &req.i18n);
                if route.view == Some(View::Trash) {
                    title = format!("{title} {}", t("general:trash"));
                }
            }
            meta.insert("title".into(), title.trim().into());
            for empty in ["description", "keywords"] {
                meta.insert(empty.into(), "".into());
            }
            if let Some(EntityConfig::Collection(collection)) = &entity {
                meta.extend(collection.admin.meta.clone());
            }
            format(req, meta)
        }
        _ => entity
            .and_then(|entity| document_page(req, route, &entity, current, segments, admin))
            .or_else(|| custom_page(req, current))
            .unwrap_or_else(|| not_found(req)),
    }
}

fn not_found(req: &Req) -> Document {
    let meta = document! {
        "title": req.t("general:notFound"),
        "description": req.t("general:pageNotFound"),
        "keywords": format!("404 {}", req.t("general:notFound")),
        "defaultOGImageType": "off",
    };
    format(req, meta)
}

fn custom_page(req: &Req, current: &str) -> Option<Document> {
    let config = &req.cms.config;
    let own = custom_view(config, current)?.config.get("meta").cloned();
    let own = own.map(object).unwrap_or_default();
    let admin = object(&config.admin.meta);
    let mut graph = document! { "title": "Payload" };
    graph.extend(graph_of(&admin));
    graph.extend(graph_of(&own));
    let mut meta =
        document! { "description": "Payload", "keywords": "Payload", "title": "Payload" };
    meta.extend(admin);
    meta.extend(own);
    meta.insert("openGraph".into(), graph.into());
    Some(format(req, meta))
}

fn document_page(
    req: &Req,
    route: &Route,
    entity: &EntityConfig,
    current: &str,
    segments: &[String],
    mut meta: Document,
) -> Option<Document> {
    let t = |key: &str| req.t(key);
    let config = &req.cms.config;
    let (name, components, own_meta) = match entity {
        EntityConfig::Collection(collection) => {
            let labels = collection.labels.as_ref();
            let name = label(labels.map(|labels| &labels.singular), &req.i18n);
            (name, &collection.admin.components, &collection.admin.meta)
        }
        EntityConfig::Global(global) => {
            let name = label(global.label.as_ref(), &req.i18n);
            (name, &global.admin.components, &global.admin.meta)
        }
    };
    let is_collection = matches!(entity, EntityConfig::Collection(_));
    let views = components.get("views");
    let is_trash = is_collection && segments.get(2).is_some_and(|segment| segment == "trash");
    let base = if is_trash {
        4
    } else {
        2 + usize::from(is_collection)
    };
    let tab = segments.get(base).map(String::as_str);
    let mut key = match (tab, segments.len() - base.min(segments.len())) {
        (None, _) => "default".to_owned(),
        (Some("api"), 1) => "api".into(),
        (Some("versions"), 1) => "versions".into(),
        (Some("versions"), 2) => "version".into(),
        _ => String::new(),
    };
    if key.is_empty() {
        let base = format!("/{}", segments.get(..base)?.join("/"));
        key = edit_view(config, views, &base, current)?.key.to_owned();
    }
    let own_view = views
        .and_then(|views| views.get("edit")?.get(&key)?.get("meta"))
        .map(object)
        .unwrap_or_default();
    match key.as_str() {
        "api" => {
            meta.insert("title".into(), format!("API - {name}").into());
            meta.insert("description".into(), format!("API - {name}").into());
            meta.insert("keywords".into(), "API".into());
        }
        "versions" => {
            let key = if is_collection {
                "version:viewingVersions"
            } else {
                "version:viewingVersionsGlobal"
            };
            let vars = document! { "entitySlug": entity.slug() };
            meta.insert("description".into(), req.t_with(key, &vars).into());
            let title = format!("{} - {name}", t("version:versions"));
            meta.insert("title".into(), title.into());
        }
        "version" => {
            let vars = document! { "entityLabel": name };
            let (key, separator) = if is_collection {
                ("version:viewingVersion", " - ")
            } else {
                ("version:viewingVersionGlobal", "")
            };
            meta.insert("description".into(), req.t_with(key, &vars).into());
            let title = format!("{}{separator}{name}", t("version:version"));
            meta.insert("title".into(), title.into());
        }
        _ => {
            let is_editing = !is_collection || route.id.is_some();
            let verb = match (is_trash, is_editing) {
                (true, _) => t("general:viewing"),
                (false, true) => t("general:editing"),
                (false, false) => t("general:creating"),
            };
            let mut graph = document! { "title": format!("{} - {name}", t("general:edit")) };
            graph.extend(graph_of(&meta));
            graph.extend(graph_of(own_meta));
            graph.extend(graph_of(&own_view));
            let title = format!("{verb} - {name}");
            meta.insert("description".into(), title.as_str().into());
            meta.insert("title".into(), title.into());
            meta.insert("keywords".into(), format!("{name}, Payload, CMS").into());
            meta.insert("openGraph".into(), graph.into());
        }
    }
    meta.extend(own_meta.clone());
    meta.extend(own_view);
    Some(format(req, meta))
}

fn label(label: Option<&Label>, i18n: &I18n) -> String {
    label
        .and_then(|label| label.resolve(i18n))
        .unwrap_or_default()
}

fn graph_of(meta: &Document) -> Document {
    meta.get("openGraph").map(object).unwrap_or_default()
}

fn text(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

fn title_text(title: Option<&Value>) -> Option<&str> {
    let title = title?;
    text(Some(title)).or_else(|| {
        let title = title.get("absolute").or_else(|| title.get("default"));
        text(title)
    })
}

fn list(value: Option<&Value>) -> Vec<Value> {
    let items = match value {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Object(icons)) if icons.contains_key("icon") => list(icons.get("icon")),
        Some(Value::Null) | None => Vec::new(),
        Some(item) => vec![item.clone()],
    };
    items
        .into_iter()
        .filter_map(|item| match item {
            Value::String(url) => Some(json!({ "url": url })),
            item => item.get("url").is_some().then_some(item),
        })
        .collect()
}

fn origin(req: &Req) -> String {
    let server_url = &req.cms.config.server_url;
    if !server_url.is_empty() {
        return server_url.trim_end_matches('/').into();
    }
    let scheme = req.uri.scheme_str().unwrap_or("http");
    match req.uri.authority() {
        Some(authority) => format!("{scheme}://{authority}"),
        None => String::new(),
    }
}

fn format(req: &Req, meta: Document) -> Document {
    let suffix = text(meta.get("titleSuffix"));
    let with_suffix = |title: &str| match suffix {
        Some(suffix) => format!("{title} {suffix}"),
        None => title.to_owned(),
    };
    let own_graph = graph_of(&meta);
    let title = title_text(meta.get("title"));
    let graph_title = text(own_graph.get("title")).or(title).unwrap_or_default();
    let graph_title = with_suffix(graph_title).trim().to_owned();
    let mut graph = document! { "description": DESCRIPTION, "siteName": "Payload App" };
    if meta
        .get("defaultOGImageType")
        .is_some_and(|kind| kind == "dynamic")
    {
        let description = text(own_graph.get("description")).unwrap_or(DESCRIPTION);
        let query = query_string(&document! { "description": description, "title": graph_title });
        let address = url::api(&req.cms.config, &format!("/og{query}"));
        let image = json!({
            "alt": graph_title,
            "height": 630,
            "url": format!("{}{address}", origin(req)),
            "width": 1200,
        });
        graph.insert("images".into(), vec![image].into());
    }
    graph.insert("title".into(), graph_title.into());
    graph.extend(own_graph);
    let images = graph.get("images").map(|images| list(Some(images)));
    let is_static = meta
        .get("defaultOGImageType")
        .is_some_and(|kind| kind == "static");
    match images {
        Some(images) => {
            graph.insert("images".into(), images.into());
        }
        None if !is_static => {
            graph.insert("images".into(), json!([]));
        }
        None => {}
    }
    let mut formatted = Document::new();
    if let Some(title) = title {
        formatted.insert("title".into(), with_suffix(title).into());
    }
    let keywords = match meta.get("keywords") {
        Some(Value::Array(words)) => {
            let words: Vec<_> = words.iter().filter_map(Value::as_str).collect();
            Some(words.join(", "))
        }
        keywords => text(keywords).map(str::to_owned),
    };
    let texts = [
        (
            "description",
            text(meta.get("description")).map(str::to_owned),
        ),
        ("keywords", keywords),
        ("robots", text(meta.get("robots")).map(str::to_owned)),
    ];
    for (key, value) in texts {
        if let Some(value) = value {
            formatted.insert(key.into(), value.into());
        }
    }
    let icons = list(meta.get("icons"));
    if !icons.is_empty() {
        formatted.insert("icons".into(), icons.into());
    }
    formatted.insert("openGraph".into(), graph.into());
    formatted
}
