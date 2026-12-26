use cargohold_contracts::{
    AfterChangeArgs, BeforeChangeArgs, Document, DocumentExt, FileRole, Function, Hook,
    ReadHookArgs, Select, SelectArgs, SelectMode, SyncFunction, Value,
};
use std::sync::Arc;

use super::{CloudFolder, Location, fields::with_prefix, folder::object_folder};
use crate::{prefix::is_supplied, replace::MANAGED, stored::entry};

pub(super) fn normalize_prefix(folder: CloudFolder) -> Hook<BeforeChangeArgs> {
    Function::new(move |args: BeforeChangeArgs| {
        let mut data = args.data;
        let stored = args.original_doc.as_ref().and_then(|doc| doc.get("prefix"));
        if args.req.file.is_some() || is_supplied(data.get("prefix"), stored) {
            let prefix = folder.doc_prefix(data.text("prefix").unwrap_or_default());
            data.insert("prefix".into(), prefix.into());
        }
        data
    })
}

pub(super) fn public_original_url(location: Location) -> Hook<ReadHookArgs> {
    Function::new(move |args: ReadHookArgs| {
        let location = location.clone();
        async move {
            let doc = args.doc;
            let Some(original) = doc.get("original").and_then(Value::as_object) else {
                return Ok(doc);
            };
            let get = |name: &str| original.text(name).filter(|text| !text.is_empty());
            let is_relative = get("url").is_none_or(|url| url.starts_with('/'));
            let Some(filename) = get("filename").filter(|_| is_relative) else {
                return Ok(doc);
            };
            let folder = object_folder(get("_objectKey"), get("prefix"));
            let mut original = original.clone();
            let doc = Arc::new(doc.clone());
            let url = location.url(&doc, filename, folder, None).await?;
            let mut doc = Arc::unwrap_or_clone(doc);
            if let Some(url) = url.filter(|url| url.as_str().is_some_and(|url| !url.is_empty())) {
                original.insert("url".into(), url);
                doc.insert("original".into(), original.into());
            }
            Ok::<_, cargohold_contracts::Error>(doc)
        }
    })
}

pub(super) fn prefixed_urls() -> Hook<AfterChangeArgs> {
    Function::new(move |args: AfterChangeArgs| {
        let mut doc = args.doc;
        let prefix = doc.text("prefix").unwrap_or_default().to_owned();
        if prefix.is_empty() || args.req.context.get(MANAGED).is_none() {
            return doc;
        }
        for role in [FileRole::Default, FileRole::Original] {
            let Some(entry) = entry(&mut doc, &role) else {
                continue;
            };
            let url = entry.text("url").filter(|url| !url.is_empty());
            if let Some(url) = url.map(|url| with_prefix(url, &prefix)) {
                entry.insert("url".into(), url.into());
            }
        }
        doc
    })
}

pub(super) fn select_locations(
    own: Option<SyncFunction<SelectArgs, Option<Select>>>,
) -> SyncFunction<SelectArgs, Option<Select>> {
    SyncFunction::new(move |args: SelectArgs| {
        let given = args.select.clone();
        let select = own.as_ref().and_then(|own| own.call(args)).or(given)?;
        Some(match select.mode() {
            SelectMode::Exclude => select,
            SelectMode::Include => with_locations(select),
        })
    })
}

fn add_location(entry: &mut Document, names: &[&str]) {
    if entry.get("url") == Some(&Value::Bool(true)) {
        entry.extend(names.iter().map(|name| ((*name).into(), true.into())));
    }
}

fn with_locations(Select(mut select): Select) -> Select {
    const NAMES: [&str; 4] = ["filename", "prefix", "_objectKey", "_stored"];
    add_location(&mut select, &NAMES);
    if let Some(Value::Object(original)) = select.get_mut("original") {
        add_location(original, &NAMES);
        if original.get("url") == Some(&Value::Bool(true)) {
            let names = ["filename", "_objectKey", "_stored"];
            select.extend(names.map(|name| (name.into(), true.into())));
        }
    }
    if let Some(Value::Object(variants)) = select.get_mut("variants") {
        for variant in variants.values_mut().filter_map(Value::as_object_mut) {
            add_location(variant, &NAMES);
        }
    }
    Select(select)
}
