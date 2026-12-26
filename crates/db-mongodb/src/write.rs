use cargohold_contracts::{Document as Data, Error, Result, Value, now_iso};
use cargohold_fields::js::{is_truthy, to_json_text};
use mongodb::bson::{Bson, Document, doc};

use crate::{
    schema::{IdKind, Kind, Level, Model, Node, Related},
    values::{number_to_bson, object_id, to_bson, to_document},
};

#[derive(Debug, Default)]
struct Operators {
    add: Document,
    increase: Document,
    push: Document,
    remove: Document,
}

struct Writer<'a> {
    model: &'a Model,
    locales: &'a [String],
    operators: Option<Operators>,
    is_new: bool,
    is_in_row: bool,
    problems: Vec<(String, String)>,
}

fn truthy(value: &Value) -> bool {
    is_truthy(Some(value))
}

fn joined(path: &str, name: impl std::fmt::Display) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{path}.{name}")
    }
}

fn shown(value: &Value) -> String {
    let kind = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "Array",
        Value::Object(_) => "Object",
    };
    let text = match value {
        Value::String(text) => text.clone(),
        value => to_json_text(value),
    };
    format!("\"{text}\" (type {kind})")
}

pub(crate) fn invalid_id() -> Error {
    Error::internal("input must be a 24 character hex string, 12 byte Uint8Array, or an integer")
        .with_name("BSONError")
}

fn expand_dotted_keys(data: &mut Data) {
    if !data.keys().any(|key| key.contains('.')) {
        return;
    }
    let dotted: Vec<String> = data
        .keys()
        .filter(|key| key.contains('.'))
        .cloned()
        .collect();
    for key in dotted {
        let (Some(value), Some((name, rest))) = (data.shift_remove(&key), key.split_once('.'))
        else {
            continue;
        };
        let is_unsafe = |part: &str| matches!(part, "" | "__proto__" | "constructor" | "prototype");
        if key.split('.').any(is_unsafe) {
            continue;
        }
        let nested = data.entry(name).or_insert(Value::Null);
        if !truthy(nested) {
            *nested = Value::Object(Data::new());
        }
        if let Value::Object(nested) = nested {
            nested.insert(rest.into(), value);
        }
    }
}

fn operand(value: &Value, name: &str) -> Option<Value> {
    value.as_object()?.get(name).cloned()
}

fn items(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        value => vec![value],
    }
}

fn is_empty(value: &Bson) -> bool {
    value.as_document().is_some_and(Document::is_empty)
}

fn without_empty(value: Bson) -> Option<Bson> {
    match value {
        Bson::Document(values) => {
            let kept = |(name, value)| Some((name, without_empty(value)?));
            let values: Document = values.into_iter().filter_map(kept).collect();
            (!values.is_empty()).then_some(Bson::Document(values))
        }
        Bson::Array(items) => {
            let kept = |item| without_empty(item).unwrap_or_else(|| Document::new().into());
            Some(items.into_iter().map(kept).collect::<Vec<_>>().into())
        }
        value => Some(value),
    }
}

impl Operators {
    fn len(&self) -> usize {
        self.add.len() + self.increase.len() + self.push.len() + self.remove.len()
    }
}

impl<'a> Writer<'a> {
    fn new(model: &'a Model, locales: &'a [String], is_new: bool) -> Self {
        Self {
            model,
            locales,
            operators: None,
            is_new,
            is_in_row: false,
            problems: Vec::new(),
        }
    }

    fn fail(&mut self, kind: &str, value: &Value, path: &str) {
        let name = path.rsplit('.').next().unwrap_or(path);
        let message = format!(
            "Cast to {kind} failed for value {} at path \"{name}\" for model \"{}\"",
            shown(value),
            self.model.name
        );
        self.problems.push((path.into(), message));
    }

    fn operator_count(&self) -> usize {
        self.operators.as_ref().map_or(0, Operators::len)
    }

    fn level(
        &mut self,
        level: &Level,
        mut data: Data,
        path: &str,
        mut stored: Document,
    ) -> Result<Document> {
        expand_dotted_keys(&mut data);
        for (name, node) in &level.nodes {
            let path = joined(path, name);
            let value = match data.swap_remove(name) {
                Some(value) => self.node(node, value, &path)?,
                None if node.is_localized => None,
                None => self.missing(node, &path)?,
            };
            if let Some(value) = value {
                stored.insert(name, value);
            }
        }
        Ok(stored)
    }

    fn missing(&mut self, node: &Node, path: &str) -> Result<Option<Bson>> {
        match &node.default {
            Some(value) => self.plain(node, value.clone(), path),
            None => {
                let has_empty = matches!(node.kind, Kind::Point) && !self.is_in_row;
                Ok(has_empty.then(|| Document::new().into()))
            }
        }
    }

    fn row(&mut self, level: &Level, row: Data, path: &str, base: Document) -> Result<Document> {
        let is_in_row = std::mem::replace(&mut self.is_in_row, true);
        let stored = self.level(level, row, path, base);
        self.is_in_row = is_in_row;
        stored
    }

    fn entries(
        &mut self,
        level: &Level,
        data: Data,
        path: &str,
        mut stored: Document,
    ) -> Result<Document> {
        for (name, value) in data {
            if let Some(node) = level.nodes.get(&name)
                && let Some(value) = self.node(node, value, &joined(path, &name))?
            {
                stored.insert(name, value);
            }
        }
        Ok(stored)
    }

    fn by_path(&mut self, level: &Level, data: Data) -> Result<Document> {
        let mut stored = Document::new();
        for (path, value) in data {
            let value = match level.nodes.get(&path) {
                Some(node) => self.node(node, value, &path)?,
                None => match level.find(&path, self.locales) {
                    Some(node) => self.plain(node, value, &path)?,
                    None => None,
                },
            };
            if let Some(value) = value {
                stored.insert(path, value);
            }
        }
        Ok(stored)
    }

    fn node(&mut self, node: &Node, value: Value, path: &str) -> Result<Option<Bson>> {
        if !node.is_localized || matches!(node.kind, Kind::Join) {
            return self.plain(node, value, path);
        }
        let mut values = match value {
            Value::Null => return Ok(Some(Bson::Null)),
            Value::Object(values) => values,
            Value::Array(_) if !self.is_new && !path.contains('.') => Data::new(),
            value => {
                self.fail("Object", &value, path);
                return Ok(None);
            }
        };
        let known = self.operator_count();
        let given = values.len();
        let mut stored = Document::new();
        for locale in self.locales {
            let path = joined(path, locale);
            let value = match values.swap_remove(locale) {
                Some(value) => self.plain(node, value, &path)?,
                None => self.missing(node, &path)?,
            };
            let value = match node.kind {
                Kind::Group(_) => value.filter(|value| !is_empty(value)),
                Kind::Json => value.and_then(without_empty),
                _ => value,
            };
            if let Some(value) = value {
                stored.insert(locale, value);
            }
        }
        let is_moved = given > 0 && self.operator_count() >= known + given;
        Ok((!is_moved).then_some(Bson::Document(stored)))
    }

    fn operator(&mut self, node: &Node, value: &Value, path: &str) -> Result<bool> {
        let Some(mut operators) = self.operators.take() else {
            return Ok(false);
        };
        let is_moved = match &node.kind {
            Kind::Number if !node.is_list => match operand(value, "$inc") {
                Some(Value::Number(amount)) => {
                    let amount = number_to_bson(amount.as_f64().unwrap_or_default());
                    operators.increase.insert(path, amount);
                    true
                }
                _ => false,
            },
            Kind::Rows(_) => match operand(value, "$push") {
                Some(Value::Array(rows)) => {
                    let rows = self.plain(node, Value::Array(rows), path)?;
                    operators.push.insert(path, doc! { "$each": rows });
                    true
                }
                Some(row @ Value::Object(_)) => {
                    let row = self.item(&node.kind, row, path)?;
                    operators.push.insert(path, row);
                    true
                }
                Some(_) => true,
                None => false,
            },
            Kind::Related(_) if node.is_list => {
                let pushed = operand(value, "$push");
                let removed = operand(value, "$remove");
                let is_moved = pushed.is_some() || removed.is_some();
                if let Some(pushed) = pushed {
                    let pushed = self.plain(node, items(pushed).into(), path)?;
                    operators.add.insert(path, doc! { "$each": pushed });
                }
                if let Some(removed) = removed {
                    let removed = self.plain(node, items(removed).into(), path)?;
                    operators.remove.insert(path, doc! { "$in": removed });
                }
                is_moved
            }
            _ => false,
        };
        self.operators = Some(operators);
        Ok(is_moved)
    }

    fn plain(&mut self, node: &Node, value: Value, path: &str) -> Result<Option<Bson>> {
        if value.is_object() && self.operator(node, &value, path)? {
            return Ok(None);
        }
        let is_list = node.is_list || matches!(node.kind, Kind::Rows(_) | Kind::Blocks(_));
        if !is_list {
            return self.item(&node.kind, value, path);
        }
        if value.is_null() {
            return Ok(Some(Bson::Null));
        }
        let values = items(value);
        let mut stored = Vec::with_capacity(values.len());
        for (index, value) in values.into_iter().enumerate() {
            stored.extend(self.item(&node.kind, value, &joined(path, index))?);
        }
        Ok(Some(Bson::Array(stored)))
    }

    fn item(&mut self, kind: &Kind, value: Value, path: &str) -> Result<Option<Bson>> {
        if value.is_null() {
            let is_left_out = match kind {
                Kind::Join => true,
                Kind::Point => self.is_in_row,
                _ => false,
            };
            return Ok((!is_left_out).then_some(Bson::Null));
        }
        let mut object = |value: Value| match value {
            Value::Object(object) => Some(object),
            value => {
                self.fail("Object", &value, path);
                None
            }
        };
        match kind {
            Kind::Group(level) => {
                let Some(data) = object(value) else {
                    return Ok(None);
                };
                let known = self.operator_count();
                let given = data.len();
                let stored = self.level(level, data, path, Document::new())?;
                let is_moved = given > 0 && self.operator_count() >= known + given;
                Ok((!is_moved).then_some(Bson::Document(stored)))
            }
            Kind::Rows(level) => match object(value) {
                Some(row) => {
                    let stored = self.row(level, row, path, Document::new())?;
                    Ok(Some(Bson::Document(stored)))
                }
                None => Ok(None),
            },
            Kind::Blocks(levels) => {
                let Some(row) = object(value) else {
                    return Ok(None);
                };
                let Some(Value::String(slug)) = row.get("blockType").cloned() else {
                    return Ok(Some(Bson::Document(Document::new())));
                };
                let Some(level) = levels.get(&slug) else {
                    return Ok(Some(Bson::Document(doc! { "blockType": slug })));
                };
                let base = doc! { "blockType": slug };
                let stored = self.row(level, row, path, base)?;
                Ok(Some(Bson::Document(stored)))
            }
            Kind::Point => match value {
                Value::Object(point) => Ok(Some(Bson::Document(self.point(point, path)))),
                value => {
                    if !self.is_new && !path.contains('.') {
                        self.fail("Object", &value, path);
                    }
                    Ok(None)
                }
            },
            Kind::Related(related) => self.relation(related, value, path),
            Kind::Join => Ok(None),
            kind => {
                let Some(stored) = kind.cast(&value) else {
                    self.fail(kind.type_name(), &value, path);
                    return Ok(None);
                };
                if self.is_new
                    && let Kind::Text { options } = kind
                    && let Bson::String(text) = &stored
                    && !options.is_empty()
                    && !options.contains(text)
                {
                    let message = format!("`{text}` is not a valid enum value for path `{path}`.");
                    self.problems.push((path.into(), message));
                }
                Ok(Some(stored))
            }
        }
    }

    fn point(&mut self, point: Data, path: &str) -> Document {
        let mut stored = Document::new();
        for (name, value) in point {
            match (name.as_str(), value) {
                ("type", value) => {
                    let kind = Kind::Text { options: vec![] };
                    match kind.cast(&value) {
                        Some(value) => {
                            stored.insert("type", value);
                        }
                        None => self.fail("string", &value, &joined(path, "type")),
                    }
                }
                ("coordinates", Value::Null) => {
                    stored.insert("coordinates", Bson::Null);
                }
                ("coordinates", value) => {
                    let mut coordinates = Vec::new();
                    for value in items(value) {
                        match Kind::Number.cast(&value) {
                            Some(value) => coordinates.push(value),
                            None => self.fail("Number", &value, &joined(path, "coordinates")),
                        }
                    }
                    stored.insert("coordinates", coordinates);
                }
                _ => {}
            }
        }
        stored
    }

    fn relation(&mut self, related: &Related, value: Value, path: &str) -> Result<Option<Bson>> {
        if related.is_polymorphic {
            let Value::Object(relation) = &value else {
                return Ok(Some(to_bson(value)));
            };
            let (Some(to), Some(id)) = (relation.get("relationTo"), relation.get("value")) else {
                return Ok(Some(to_bson(value)));
            };
            let kind = to.as_str().and_then(|to| related.ids.get(to));
            let Some(kind) = kind else {
                return Ok(Some(to_bson(value)));
            };
            let id = match (kind, id) {
                (IdKind::ObjectId, Value::String(id)) => {
                    Bson::ObjectId(object_id(id).ok_or_else(invalid_id)?)
                }
                (_, id) => to_bson(id.clone()),
            };
            return Ok(Some(
                doc! { "relationTo": to_bson(to.clone()), "value": id }.into(),
            ));
        }
        let kind = related.only().unwrap_or(IdKind::ObjectId);
        if kind == IdKind::ObjectId
            && let Value::String(id) = &value
            && !id.is_empty()
        {
            let id = object_id(id).ok_or_else(invalid_id)?;
            return Ok(Some(Bson::ObjectId(id)));
        }
        let stored = kind.cast(&value);
        if stored.is_none() {
            self.fail(kind.name(), &value, path);
        }
        Ok(stored)
    }

    fn check(&self) -> Result<()> {
        let Some((_, first)) = self.problems.first() else {
            return Ok(());
        };
        if !self.is_new {
            return Err(Error::internal(first).with_name("CastError"));
        }
        let problems = self.problems.iter();
        let problems: Vec<_> = problems
            .map(|(path, message)| format!("{path}: {message}"))
            .collect();
        let message = format!(
            "{} validation failed: {}",
            self.model.name,
            problems.join(", ")
        );
        Err(Error::internal(message).with_name("ValidationError"))
    }
}

pub(crate) fn add_dates(data: &mut Data, is_new: bool) {
    if is_new && !data.get("createdAt").is_some_and(truthy) {
        data.insert("createdAt".into(), now_iso().into());
    }
    match data.get("updatedAt") {
        None => {
            data.insert("updatedAt".into(), now_iso().into());
        }
        Some(Value::Null) => {
            data.shift_remove("updatedAt");
        }
        Some(_) => {}
    }
}

pub(crate) fn new_document(
    model: &Model,
    locales: &[String],
    mut data: Data,
    id: Bson,
) -> Result<Document> {
    add_dates(&mut data, true);
    let mut writer = Writer::new(model, locales, true);
    let mut stored = writer.level(&model.level, data, "", doc! { "_id": id })?;
    writer.check()?;
    stored.insert("__v", 0);
    Ok(stored)
}

fn is_touched(touched: &[String], path: &str) -> bool {
    let is_inside = |inner: &str, outer: &str| {
        let rest = inner.strip_prefix(outer);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    let mut touched = touched.iter();
    touched.any(|known| is_inside(known, path) || is_inside(path, known))
}

pub(crate) fn update(
    model: &Model,
    locales: &[String],
    mut data: Data,
    upserts: Option<&Document>,
) -> Result<Document> {
    let has_updated_at = data.contains_key("updatedAt");
    let has_created_at = data.get("createdAt").is_some()
        || data
            .iter()
            .any(|(name, value)| name.starts_with('$') && value.get("createdAt").is_some());
    add_dates(&mut data, false);
    let updated_at = data.get("updatedAt").cloned();
    let raw: Vec<String> = data
        .keys()
        .filter(|name| name.starts_with('$'))
        .cloned()
        .collect();
    let raw: Vec<(String, Value)> = raw
        .into_iter()
        .filter_map(|name| data.shift_remove_entry(&name))
        .collect();
    expand_dotted_keys(&mut data);
    let mut writer = Writer::new(model, locales, false);
    writer.operators = Some(Operators::default());
    let mut set = writer.entries(&model.level, data, "", Document::new())?;
    let moved = writer.operators.take().unwrap_or_default();
    let mut on_insert = Document::new();
    let mut operations = Document::new();
    for (name, stored) in [
        ("$inc", moved.increase),
        ("$push", moved.push),
        ("$addToSet", moved.add),
        ("$pull", moved.remove),
    ] {
        if !stored.is_empty() {
            operations.insert(name, stored);
        }
    }
    for (name, value) in raw {
        let Value::Object(values) = value else {
            return Err(Error::internal(format!(
                "Invalid atomic update value for {name}. Expected an object."
            )));
        };
        match name.as_str() {
            "$set" => set.extend(writer.by_path(&model.level, values)?),
            "$setOnInsert" => on_insert.extend(writer.by_path(&model.level, values)?),
            _ => match operations.get_mut(&name) {
                Some(Bson::Document(known)) => known.extend(to_document(values)),
                _ => {
                    operations.insert(name, to_document(values));
                }
            },
        }
    }
    if !set.is_empty() {
        operations.insert("$set", set);
    }
    let mut touched = Vec::new();
    for (_, stored) in &operations {
        if let Bson::Document(stored) = stored {
            touched.extend(stored.keys().cloned());
        }
    }
    touched.extend(on_insert.keys().cloned());
    if let Some(filter) = upserts {
        equality_paths(filter, &mut touched);
        if !has_created_at && let Some(node) = model.level.nodes.get("createdAt") {
            let created_at = match updated_at.filter(|_| !has_updated_at) {
                Some(updated_at) => updated_at,
                None => now_iso().into(),
            };
            if let Some(created_at) = writer.node(node, created_at, "createdAt")? {
                on_insert.insert("createdAt", created_at);
            }
        }
        for (name, node) in &model.level.nodes {
            if let Some(value) = &node.default
                && !node.is_localized
                && !is_touched(&touched, name)
                && let Some(value) = writer.plain(node, value.clone(), name)?
            {
                on_insert.insert(name, value);
            }
        }
        on_insert.insert("__v", 0);
    }
    if !on_insert.is_empty() {
        operations.insert("$setOnInsert", on_insert);
    }
    writer.check()?;
    Ok(operations)
}

fn equality_paths(filter: &Document, paths: &mut Vec<String>) {
    for (path, condition) in filter {
        match (path.as_str(), condition) {
            ("$and", Bson::Array(filters)) => {
                for filter in filters.iter().filter_map(Bson::as_document) {
                    equality_paths(filter, paths);
                }
            }
            ("$or", Bson::Array(filters)) if filters.len() == 1 => {
                if let Some(filter) = filters[0].as_document() {
                    equality_paths(filter, paths);
                }
            }
            (path, _) if path.starts_with('$') => {}
            (path, Bson::Document(condition)) => {
                let has_operators = condition.keys().any(|key| key.starts_with('$'));
                let is_single = condition
                    .get_array("$in")
                    .is_ok_and(|values| values.len() == 1);
                if !has_operators || condition.contains_key("$eq") || is_single {
                    paths.push(path.into());
                }
            }
            (path, _) => paths.push(path.into()),
        }
    }
}
