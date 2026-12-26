use std::collections::HashSet;

use cargohold_contracts::{Document, Value};

use super::{
    Format,
    columns::{PathPattern, is_or_starts},
    fields::{FieldTransformArgs, Transforms, log_failure, write_reference},
};

pub(super) fn flatten(data: &Document, selected: &[String], transforms: &Transforms) -> Document {
    let mut flattener = Flattener {
        data,
        row: Document::new(),
        transforms,
    };
    let names: HashSet<_> = selected
        .iter()
        .filter_map(|path| path.split('.').next())
        .collect();
    for (name, value) in data {
        if names.is_empty() || names.contains(name.as_str()) {
            flattener.add(name, name, value, data);
        }
    }
    let row = flattener.row;
    if selected.is_empty() {
        return row;
    }
    let mut ordered = Document::new();
    for path in selected {
        let pattern = PathPattern::of_field(path);
        for (column, value) in &row {
            if !ordered.contains_key(column) && pattern.matches(column) {
                ordered.insert(column.clone(), value.clone());
            }
        }
    }
    ordered
}

struct Flattener<'a> {
    data: &'a Document,
    row: Document,
    transforms: &'a Transforms,
}

impl Flattener<'_> {
    fn add(&mut self, path: &str, schema_path: &str, value: &Value, siblings: &Document) {
        let Some(transform) = self.transforms.get(schema_path) else {
            return self.add_plain(path, schema_path, value);
        };
        let is_object = value.is_object();
        let known = if is_object {
            self.own_columns(path)
        } else {
            HashSet::new()
        };
        let result = transform.call(FieldTransformArgs {
            column_name: path,
            data: self.data,
            format: Format::Csv,
            sibling_data: &mut self.row,
            sibling_doc: siblings,
            value,
        });
        let is_nested = is_object || value.is_array();
        match result {
            Err(error) => {
                let fallback = match is_nested {
                    true => "default flattening",
                    false => "original value",
                };
                log_failure("beforeExport", path, fallback, &error);
                self.add_plain(path, schema_path, value);
            }
            Ok(None) if is_object && !self.own_columns(path).is_subset(&known) => {}
            Ok(None) if is_nested => self.add_plain(path, schema_path, value),
            Ok(None) => {}
            Ok(Some(Value::Null)) if is_nested => {}
            Ok(Some(changed)) => {
                let is_alike =
                    is_object && changed.is_object() || value.is_array() && changed.is_array();
                if is_alike {
                    self.add_plain(path, schema_path, &changed);
                } else {
                    self.row.insert(path.into(), changed);
                }
            }
        }
    }

    fn own_columns(&self, path: &str) -> HashSet<String> {
        let columns = self.row.keys().filter(|column| is_or_starts(column, path));
        columns.cloned().collect()
    }

    fn add_plain(&mut self, path: &str, schema_path: &str, value: &Value) {
        match value {
            Value::Object(document) => self.add_document(path, schema_path, document),
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    let path = format!("{path}_{index}");
                    match item {
                        Value::Object(document) => self.add_row(path, schema_path, item, document),
                        _ => {
                            self.row.insert(path, item.clone());
                        }
                    }
                }
            }
            _ => {
                self.row.insert(path.into(), value.clone());
            }
        }
    }

    fn add_row(&mut self, path: String, schema_path: &str, item: &Value, document: &Document) {
        let block = document.get("blockType").and_then(Value::as_str);
        let (path, schema_path) = match block {
            Some(slug) => (format!("{path}_{slug}"), format!("{schema_path}_{slug}")),
            None => (path, schema_path.into()),
        };
        if !write_reference(&mut self.row, &path, item) {
            self.add_document(&path, &schema_path, document);
        }
    }

    fn add_document(&mut self, path: &str, schema_path: &str, document: &Document) {
        for (name, value) in document {
            let path = format!("{path}_{name}");
            let schema_path = format!("{schema_path}_{name}");
            self.add(&path, &schema_path, value, document);
        }
    }
}
