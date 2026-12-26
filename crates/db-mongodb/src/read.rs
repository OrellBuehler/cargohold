use cargohold_contracts::{Document as Data, Value};
use mongodb::bson::{Bson, Document};

use crate::{
    schema::{Kind, Level, Model, Models, Node},
    values::{from_bson, from_document},
};

const RESERVED: [&str; 2] = ["globalType", "id"];

fn keep_known(level: &Level, data: &mut Data, locales: &[String], reserved: &[&str]) {
    data.retain(|name, value| match level.nodes.get(name) {
        Some(node) => {
            keep_known_in(node, value, locales);
            true
        }
        None => reserved.contains(&name.as_str()),
    });
}

fn keep_known_in(node: &Node, value: &mut Value, locales: &[String]) {
    if !matches!(node.kind, Kind::Group(_) | Kind::Rows(_) | Kind::Blocks(_)) {
        return;
    }
    if !node.is_localized {
        return keep_known_items(&node.kind, value, locales);
    }
    if let Value::Object(values) = value {
        values.retain(|locale, value| {
            keep_known_items(&node.kind, value, locales);
            locales.contains(locale)
        });
    }
}

fn keep_known_items(kind: &Kind, value: &mut Value, locales: &[String]) {
    match (kind, value) {
        (Kind::Group(level), Value::Object(data)) => keep_known(level, data, locales, &[]),
        (Kind::Rows(level), Value::Array(rows)) => rows.retain_mut(|row| {
            let row = row.as_object_mut();
            row.map(|row| keep_known(level, row, locales, &[]))
                .is_some()
        }),
        (Kind::Blocks(levels), Value::Array(rows)) => rows.retain_mut(|row| {
            let Some(row) = row.as_object_mut() else {
                return false;
            };
            let slug = row.get("blockType").and_then(Value::as_str);
            let level = slug.and_then(|slug| levels.get(slug));
            level
                .map(|level| keep_known(level, row, locales, &[]))
                .is_some()
        }),
        _ => {}
    }
}

pub(crate) fn document(
    model: &Model,
    models: &Models,
    keeps_unknown: bool,
    mut stored: Document,
) -> Data {
    stored.remove("__v");
    let id = stored.remove("_id").filter(|id| *id != Bson::Null);
    let mut data = from_document(stored);
    if !keeps_unknown {
        keep_known(&model.level, &mut data, &models.locales, &RESERVED);
    }
    if let Some(id) = id {
        data.shift_remove("id");
        data.insert("id".into(), from_bson(id));
    }
    data
}
