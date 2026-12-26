use std::collections::HashSet;

use cargohold_contracts::{
    Block, BlockRef, DefaultValue, DefaultValueArgs, Document, Field, FieldKind, I18n, IdType,
    Label, Req, Result, SanitizedConfig, Value, js_number,
};
use cargohold_fields::js::{is_truthy, parse_float, to_text};

use super::state::Place;

pub(super) fn float(text: &str) -> Value {
    js_number(parse_float(text))
}

fn to_number(value: Value) -> Value {
    match value {
        Value::String(text) if text.trim().is_empty() => Value::Null,
        Value::String(text) => match float(&text) {
            Value::Null => "NaN".into(),
            number => number,
        },
        value => value,
    }
}

fn is_blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => matches!(text.as_str(), "" | "none" | "null"),
        _ => false,
    }
}

fn related_id(value: &Value, collection: Option<&str>, config: &SanitizedConfig) -> Value {
    let id = value.get("id").filter(|_| value.is_object());
    let id = id.unwrap_or(value).clone();
    match collection.and_then(|slug| config.collection(slug)) {
        Some(related) if related.custom_id_type == Some(IdType::Number) => {
            match float(&to_text(&id)) {
                Value::Null => "NaN".into(),
                number => number,
            }
        }
        _ => id,
    }
}

fn related(field: &Field, value: &Value, config: &SanitizedConfig) -> Option<Value> {
    let relation = field.relation_to()?;
    if is_blank(value) {
        return Some(if field.has_many() {
            Value::Array(Vec::new())
        } else {
            Value::Null
        });
    }
    let clean = |item: &Value| {
        if !relation.is_polymorphic() {
            let collection = relation.collections().first();
            return related_id(item, collection.map(String::as_str), config);
        }
        let Some(link) = item.as_object() else {
            return item.clone();
        };
        let mut link = link.clone();
        if let Some(id) = link.get("value") {
            let id = related_id(id, link.get("relationTo").and_then(Value::as_str), config);
            link.insert("value".into(), id);
        }
        link.into()
    };
    match value {
        Value::Array(items) => Some(items.iter().map(clean).collect()),
        value if field.has_many() || !is_truthy(Some(value)) => None,
        value => Some(clean(value)),
    }
}

pub(super) fn sanitize(field: &Field, value: &Value, config: &SanitizedConfig) -> Option<Value> {
    if field.name() == Some("id") {
        match (&field.kind, value) {
            (FieldKind::Number(_), Value::String(text)) => return Some(float(text)),
            (FieldKind::Text(_), value) if !value.is_null() && !value.is_string() => {
                return Some(to_text(value).into());
            }
            _ => {}
        }
    }
    match (&field.kind, value) {
        (FieldKind::Array(_) | FieldKind::Blocks(_), value) => {
            let is_zero = value.as_f64() == Some(0.0) || value.as_str() == Some("0");
            is_zero.then(|| Value::Array(Vec::new()))
        }
        (FieldKind::Checkbox(_), Value::String(text)) => match text.as_str() {
            "true" => Some(true.into()),
            "false" | "" => Some(false.into()),
            _ => None,
        },
        (FieldKind::Number(_), Value::String(text)) => Some(float(text)),
        (FieldKind::Point(_), Value::Array(coordinates)) => {
            Some(coordinates.iter().cloned().map(to_number).collect())
        }
        (FieldKind::Relationship(_) | FieldKind::Upload(_), value) => related(field, value, config),
        (FieldKind::RichText(_), Value::String(text)) => text.parse().ok(),
        _ => None,
    }
}

pub(super) async fn default_value(field: &Field, req: &Req) -> Result<Option<Value>> {
    match &field.default_value {
        None => Ok(None),
        Some(DefaultValue::Value(value)) => Ok(Some(value.clone())),
        Some(DefaultValue::Function(function)) => {
            function.call(DefaultValueArgs { req: req.clone() }).await
        }
    }
}

pub(crate) fn find_block<'a>(
    config: &'a SanitizedConfig,
    blocks: &'a [BlockRef],
    slug: &Value,
) -> Option<&'a Block> {
    let slug = slug.as_str()?;
    blocks.iter().find_map(|block| match block {
        BlockRef::Slug(own) if own == slug => config.block(slug).map(|block| &block.block),
        BlockRef::Block(block) if block.slug == slug => Some(&**block),
        _ => None,
    })
}

pub(super) fn label_text(label: Option<&Label>, name: Option<&str>, i18n: &I18n) -> String {
    label
        .and_then(|label| label.resolve(i18n))
        .filter(|label| !label.is_empty())
        .or_else(|| name.map(Into::into))
        .unwrap_or_default()
}

pub(super) fn label_path(parent: &str, label: &str) -> String {
    let mut letters = label.chars();
    let Some(first) = letters.next() else {
        return parent.into();
    };
    let label = first.to_uppercase().chain(letters).collect::<String>();
    if parent.is_empty() {
        label
    } else {
        format!("{parent} > {label}")
    }
}

pub(crate) fn pick_locale(
    config: &SanitizedConfig,
    fields: &[Field],
    data: &mut Document,
    locale: &str,
    is_localized: bool,
) {
    for field in fields {
        let Some(name) = field.name().filter(|_| field.affects_data()) else {
            pick_locale(config, field.fields(), data, locale, is_localized);
            continue;
        };
        let Some(value) = data.get_mut(name) else {
            continue;
        };
        let mut picked = Some(value.take());
        if field.localized && !is_localized {
            picked = picked.and_then(|value| match value {
                Value::Object(mut values) => values.shift_remove(locale),
                value => Some(value),
            });
        }
        if matches!(field.kind, FieldKind::Point(_)) {
            picked = picked.and_then(coordinates);
        }
        let Some(picked) = picked else {
            data.shift_remove(name);
            continue;
        };
        *value = picked;
        let is_localized = is_localized || field.localized;
        match (&field.kind, value) {
            (FieldKind::Blocks(blocks), Value::Array(rows)) => {
                for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                    let kind = row.get("blockType").cloned().unwrap_or_default();
                    if let Some(block) = find_block(config, &blocks.blocks, &kind) {
                        pick_locale(config, &block.fields, row, locale, is_localized);
                    }
                }
            }
            (FieldKind::Array(_), Value::Array(rows)) => {
                for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                    pick_locale(config, field.fields(), row, locale, is_localized);
                }
            }
            (_, Value::Object(group)) => {
                pick_locale(config, field.fields(), group, locale, is_localized);
            }
            _ => {}
        }
    }
}

fn coordinates(value: Value) -> Option<Value> {
    if value.is_array() {
        return Some(value);
    }
    let coordinates = value.get("coordinates")?;
    (coordinates.as_array()?.len() == 2).then(|| coordinates.clone())
}

pub(crate) fn merge(target: &Document, source: &Document) -> Document {
    let mut merged = target.clone();
    for (key, value) in source {
        let value = match (merged.get(key), value) {
            (Some(Value::Object(target)), Value::Object(source)) => merge(target, source).into(),
            _ => value.clone(),
        };
        merged.insert(key.clone(), value);
    }
    merged
}

pub(super) fn unflatten(place: &Place) {
    if place.read(|data| data.keys().any(|key| key.contains('.'))) {
        place.change(|data| *data = unflattened(std::mem::take(data)));
    }
}

fn unflattened(data: Document) -> Document {
    let mut entries: Vec<_> = data.into_iter().collect();
    entries.sort_by_key(|(key, _)| key.encode_utf16().count());
    let mut result = Value::Object(Document::new());
    let mut cleared = HashSet::new();
    for (key, value) in entries {
        let segments: Vec<_> = key.split('.').collect();
        if segments.contains(&"__proto__") {
            continue;
        }
        if value.as_array().is_some_and(Vec::is_empty) {
            cleared.insert(key.clone());
        }
        insert_at(&mut result, &segments, value, &cleared);
    }
    match result {
        Value::Object(result) => result,
        _ => Document::new(),
    }
}

fn insert_at(root: &mut Value, segments: &[&str], value: Value, cleared: &HashSet<String>) {
    let mut level = root;
    for (depth, segment) in segments.iter().enumerate() {
        let slot = match level {
            Value::Object(object) => object.entry(*segment).or_insert(Value::Null),
            Value::Array(items) => {
                let Ok(index) = segment.parse::<usize>() else {
                    return;
                };
                if index > items.len() + 1000 {
                    return;
                }
                while items.len() <= index {
                    items.push(Value::Null);
                }
                &mut items[index]
            }
            _ => return,
        };
        let Some(next) = segments.get(depth + 1) else {
            *slot = value;
            return;
        };
        if cleared.contains(&segments[..=depth].join(".")) {
            return;
        }
        if slot.is_null() {
            *slot = if next.parse::<usize>().is_ok() {
                Value::Array(Vec::new())
            } else {
                Document::new().into()
            };
        }
        level = slot;
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{
        Collection, Config, Memory, SanitizedCollection, array, checkbox, document, json, number,
        point, relationship, text,
    };

    use super::*;

    fn config() -> SanitizedConfig {
        let mut things = SanitizedCollection::from(Collection::new("things").field(number("id")));
        things.custom_id_type = Some(IdType::Number);
        SanitizedConfig {
            settings: Config::new("secret", Memory).settings,
            collections: vec![
                std::sync::Arc::new(things),
                std::sync::Arc::new(Collection::new("posts").into()),
            ],
            globals: Vec::new(),
            blocks: Vec::new(),
        }
    }

    #[test]
    fn incoming_values_get_the_type_of_their_field() {
        let config = config();
        let check = |field: Field, value: Value, expected: Value| {
            let clean = sanitize(&field, &value, &config).unwrap_or(value);
            assert_eq!(clean, expected);
        };
        check(array("rows").into(), json!(0), json!([]));
        check(checkbox("on").into(), json!("true"), json!(true));
        check(checkbox("on").into(), json!(""), json!(false));
        check(number("count").into(), json!(" 7 "), json!(7));
        check(number("count").into(), json!(""), Value::Null);
        check(number("id").into(), json!("12"), json!(12));
        check(text("id").into(), json!(12), json!("12"));
        check(point("at").into(), json!(["1.5", 2]), json!([1.5, 2]));

        let many = || relationship("many", "posts").has_many(true);
        check(many().into(), json!("null"), json!([]));
        check(many().into(), json!([{ "id": 3 }, 4]), json!([3, 4]));
        check(relationship("one", "posts").into(), json!(""), Value::Null);
        check(relationship("one", "things").into(), json!("8"), json!(8));
        check(
            relationship("many", "things").has_many(true).into(),
            json!(["8", 9, null, [], "x", ""]),
            json!([8, 9, "NaN", "NaN", "NaN", "NaN"]),
        );
        check(
            relationship("any", ["things", "posts"]).into(),
            json!({ "relationTo": "things", "value": { "id": "9" } }),
            json!({ "relationTo": "things", "value": 9 }),
        );
    }

    #[test]
    fn keys_with_dots_become_objects() {
        let data = document! {
            "title": "a",
            "group.name": "b",
            "rows.0.name": "c",
            "rows.1.name": "d",
            "empty": [],
            "empty.0.name": "e",
            "title.sub": "f",
            "__proto__.x": 1,
        };
        assert_eq!(
            unflattened(data),
            document! {
                "title": "a",
                "group": { "name": "b" },
                "rows": [{ "name": "c" }, { "name": "d" }],
                "empty": [],
            }
        );
    }

    #[test]
    fn merging_replaces_arrays() {
        assert_eq!(
            merge(
                &document! { "a": { "b": 1, "c": 2 }, "d": [1, 2], "e": 1 },
                &document! { "a": { "b": 3 }, "d": [4], "f": null },
            ),
            document! { "a": { "b": 3, "c": 2 }, "d": [4], "e": 1, "f": null }
        );
    }
}
