use cargohold_contracts::{Document, DocumentExt, SanitizedConfig, Value};
use indexmap::IndexMap;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use crate::Ask;

const INTERNAL: &str = "payload-";

pub fn encode(text: &str) -> String {
    utf8_percent_encode(text, NON_ALPHANUMERIC).to_string()
}

fn leaves(value: &Value, path: &str, found: &mut IndexMap<String, Value>) {
    match value {
        Value::Object(object) if !object.contains_key("root") => {
            for (key, value) in object {
                let inner = match path {
                    "" => key.clone(),
                    path => format!("{path}.{key}"),
                };
                leaves(value, &inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| leaves(item, path, found)),
        Value::Object(_) | Value::Null => {}
        value => {
            found.entry(path.into()).or_insert_with(|| value.clone());
        }
    }
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        value => value.to_string(),
    }
}

pub fn is_internal(slug: &str) -> bool {
    slug.starts_with(INTERNAL)
}

pub fn start(config: &SanitizedConfig) -> Vec<Ask> {
    let api = &config.routes.api;
    let mut asks = vec![Ask::get(format!("{api}/access"))];
    for collection in &config.collections {
        let base = format!("{api}/{}", collection.slug);
        if collection.auth.get().is_some() {
            asks.extend(["me", "init"].map(|path| Ask::get(format!("{base}/{path}"))));
        }
        asks.push(Ask::get(format!("{base}/count")));
        for depth in 0..=2 {
            asks.push(Ask::get(format!("{base}?limit=20&depth={depth}")));
        }
        if is_internal(&collection.slug) {
            continue;
        }
        asks.extend(
            [
                "limit=1&page=2",
                "pagination=false&sort=-id",
                "draft=true&depth=1",
                "trash=true",
            ]
            .map(|query| Ask::get(format!("{base}?{query}"))),
        );
        if config.localization.is_some() {
            asks.push(Ask::get(format!("{base}?locale=all&depth=0")));
        }
        if collection.versions.get().is_some() {
            asks.extend(
                [
                    "versions?limit=5&depth=0",
                    "versions?limit=5&depth=1",
                    "versions/count",
                ]
                .map(|path| Ask::get(format!("{base}/{path}"))),
            );
        }
    }
    for global in &config.globals {
        let base = format!("{api}/globals/{}", global.slug);
        asks.extend((0..=2).map(|depth| Ask::get(format!("{base}?depth={depth}"))));
        asks.push(Ask::new("POST", format!("{base}/access")));
        if global.versions.get().is_some() {
            asks.push(Ask::get(format!("{base}/versions?limit=5&depth=0")));
        }
    }
    asks
}

pub fn about_documents(base: &str, docs: &[Document], versions: &[Document]) -> Vec<Ask> {
    let mut asks = Vec::new();
    let mut found = IndexMap::new();
    for doc in docs {
        for (key, value) in doc {
            leaves(value, key, &mut found);
        }
        let Some(id) = doc.id() else { continue };
        asks.extend(
            ["depth=0", "depth=2", "depth=1&draft=true"]
                .map(|query| Ask::get(format!("{base}/{id}?{query}"))),
        );
        asks.push(Ask::new("POST", format!("{base}/access/{id}")));
        let key = doc.keys().find(|key| *key != "id").cloned();
        if let Some(key) = key {
            let key = encode(&key);
            asks.push(Ask::get(format!("{base}/{id}?depth=0&select[{key}]=true")));
        }
    }
    for version in versions.iter().filter_map(DocumentExt::id) {
        asks.push(Ask::get(format!("{base}/versions/{version}?depth=0")));
    }
    for (path, value) in found {
        let is_kind = path.ends_with(".blockType") || path.ends_with(".relationTo");
        let path = encode(&path);
        let value = encode(&plain(&value));
        asks.extend([
            Ask::get(format!("{base}?depth=0&where[{path}][equals]={value}")),
            Ask::get(format!("{base}?depth=0&sort={path},id&limit=5")),
        ]);
        if !is_kind {
            asks.extend([
                Ask::get(format!(
                    "{base}?depth=0&where[{path}][not_equals]={value}&limit=3"
                )),
                Ask::get(format!("{base}?depth=0&where[{path}][exists]=true&limit=3")),
            ]);
        }
    }
    asks
}

pub fn files(value: &Value, api: &str, found: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            let url = object.text("url").filter(|url| url.contains("/file/"));
            if let Some(url) = url
                && let Some(start) = url.find(&format!("{api}/"))
                && !found.iter().any(|own| own == &url[start..])
            {
                found.push(url[start..].to_owned());
            }
            object.values().for_each(|value| files(value, api, found));
        }
        Value::Array(items) => items.iter().for_each(|item| files(item, api, found)),
        _ => {}
    }
}

pub fn pages(config: &SanitizedConfig, first: &IndexMap<String, String>) -> Vec<Ask> {
    let admin = &config.routes.admin;
    let mut asks: Vec<_> = ["", "/login", "/account", "/nothing-here"]
        .map(|page| Ask::page(format!("{admin}{page}")))
        .into();
    for collection in &config.collections {
        if is_internal(&collection.slug) {
            continue;
        }
        let base = format!("{admin}/collections/{}", collection.slug);
        asks.push(Ask::page(base.clone()));
        if let Some(id) = first.get(&collection.slug) {
            asks.push(Ask::page(format!("{base}/{id}")));
        }
    }
    let globals = config.globals.iter();
    let globals = globals.filter(|global| !is_internal(&global.slug));
    asks.extend(globals.map(|global| Ask::page(format!("{admin}/globals/{}", global.slug))));
    asks
}
