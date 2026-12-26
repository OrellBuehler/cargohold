use std::{collections::HashMap, fmt, sync::Arc};

use cargohold_contracts::{
    BlockRef, Document, Field, FieldBuilder, FieldKind, FlattenedBlock, FlattenedBlockRef,
    FlattenedField, IntoOutput, Result, SanitizedConfig, Value, js_number, json,
};
use cargohold_js::{Js, iso_date, log, parse_float, parse_json, stringify, time_of};

use super::{Format, columns::join};

pub(super) const CUSTOM: &str = "plugin-import-export";

pub struct FieldTransformArgs<'a> {
    pub column_name: &'a str,
    pub data: &'a Document,
    pub format: Format,
    pub sibling_data: &'a mut Document,
    pub sibling_doc: &'a Document,
    pub value: &'a Value,
}

type Change = dyn for<'a> Fn(FieldTransformArgs<'a>) -> Result<Option<Value>> + Send + Sync;

#[derive(Clone)]
pub(super) struct Transform(Arc<Change>);

impl Transform {
    fn new<R: IntoOutput<Option<Value>>>(
        change: impl for<'a> Fn(FieldTransformArgs<'a>) -> R + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(move |args| change(args).into_output()))
    }

    pub(super) fn call(&self, args: FieldTransformArgs<'_>) -> Result<Option<Value>> {
        (self.0)(args)
    }
}

impl fmt::Debug for Transform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Transform")
    }
}

#[derive(Clone, Default)]
struct OwnTransforms {
    before_export: Option<Transform>,
    before_import: Option<Transform>,
}

pub trait ImportExportField {
    #[must_use]
    fn before_export<R: IntoOutput<Option<Value>>>(
        self,
        change: impl for<'a> Fn(FieldTransformArgs<'a>) -> R + Send + Sync + 'static,
    ) -> Self;

    #[must_use]
    fn before_import<R: IntoOutput<Option<Value>>>(
        self,
        change: impl for<'a> Fn(FieldTransformArgs<'a>) -> R + Send + Sync + 'static,
    ) -> Self;

    #[must_use]
    fn disable_import_export(self) -> Self;
}

impl<K> ImportExportField for FieldBuilder<K> {
    fn before_export<R: IntoOutput<Option<Value>>>(
        mut self,
        change: impl for<'a> Fn(FieldTransformArgs<'a>) -> R + Send + Sync + 'static,
    ) -> Self {
        own_transforms(&mut self).before_export = Some(Transform::new(change));
        with_hook(self, "beforeExport")
    }

    fn before_import<R: IntoOutput<Option<Value>>>(
        mut self,
        change: impl for<'a> Fn(FieldTransformArgs<'a>) -> R + Send + Sync + 'static,
    ) -> Self {
        own_transforms(&mut self).before_import = Some(Transform::new(change));
        with_hook(self, "beforeImport")
    }

    fn disable_import_export(mut self) -> Self {
        own_custom(&mut self).insert("disabled".into(), true.into());
        self
    }
}

fn own_transforms<K>(field: &mut FieldBuilder<K>) -> &mut OwnTransforms {
    field.base.typed_custom.get_or_insert_default()
}

fn own_custom<K>(field: &mut FieldBuilder<K>) -> &mut Document {
    object_at(&mut field.base.custom, CUSTOM)
}

fn with_hook<K>(mut field: FieldBuilder<K>, name: &str) -> FieldBuilder<K> {
    let hooks = object_at(own_custom(&mut field), "hooks");
    hooks.insert(name.into(), json!({ "$function": true }));
    field
}

pub(super) fn object_at<'a>(parent: &'a mut Document, key: &str) -> &'a mut Document {
    let child = parent.entry(key).or_insert(Value::Null);
    if !child.is_object() {
        *child = Value::Object(Document::new());
    }
    match child {
        Value::Object(child) => child,
        _ => unreachable!(),
    }
}

pub(super) fn is_disabled(field: &Field) -> bool {
    let custom = field.base.custom.get(CUSTOM);
    custom.is_some_and(|custom| custom["disabled"] == true)
}

pub(super) type Transforms = HashMap<String, Transform>;

pub(super) fn export_transforms(fields: &[FlattenedField]) -> Transforms {
    let mut transforms = Transforms::new();
    collect(fields, "", export_transform, &mut transforms);
    transforms
}

pub(super) fn import_transforms(fields: &[FlattenedField]) -> Transforms {
    let mut transforms = Transforms::new();
    collect(fields, "", import_transform, &mut transforms);
    transforms
}

fn collect(
    fields: &[FlattenedField],
    parent: &str,
    transform: fn(&Field, &str) -> Option<Transform>,
    transforms: &mut Transforms,
) {
    for field in fields {
        let Some(name) = field.name() else {
            continue;
        };
        let path = join(parent, name);
        if let FieldKind::Blocks(_) = field.kind {
            for block in inline_blocks(field) {
                let path = join(&path, &block.slug);
                collect(&block.flattened_fields, &path, transform, transforms);
            }
            continue;
        }
        if let Some(transform) = transform(field, &path) {
            transforms.insert(path.clone(), transform);
        }
        collect(&field.fields, &path, transform, transforms);
    }
}

pub(super) fn inline_blocks(field: &FlattenedField) -> impl Iterator<Item = &Arc<FlattenedBlock>> {
    field.blocks.iter().filter_map(|block| match block {
        FlattenedBlockRef::Slug(_) => None,
        FlattenedBlockRef::Block(block) => Some(block),
    })
}

fn own_transform(field: &Field) -> Option<&OwnTransforms> {
    field.base.typed_custom.get()
}

fn export_transform(field: &Field, path: &str) -> Option<Transform> {
    if let Some(own) = own_transform(field).and_then(|own| own.before_export.clone()) {
        return Some(own);
    }
    let path = path.to_owned();
    let is_polymorphic = field.relation_to().is_some_and(|to| to.is_polymorphic());
    Some(match &field.kind {
        FieldKind::Json(_) | FieldKind::RichText(_) => {
            Transform::new(|args: FieldTransformArgs| {
                Some(match (args.format, args.value) {
                    (Format::Csv, Value::Array(_) | Value::Object(_)) => {
                        stringify(args.value).into()
                    }
                    (_, value) => value.clone(),
                })
            })
        }
        FieldKind::Date(_) => Transform::new(|args: FieldTransformArgs| args.value.clone()),
        FieldKind::Relationship(_) | FieldKind::Upload(_) => {
            match (field.has_many(), is_polymorphic) {
                (false, false) => Transform::new(|args: FieldTransformArgs| {
                    Some(id_of(args.value).unwrap_or(args.value).clone())
                }),
                (false, true) => Transform::new(move |args| export_reference(args, &path)),
                (true, false) => Transform::new(move |args| export_ids(args, &path)),
                (true, true) => Transform::new(move |args| export_references(args, &path)),
            }
        }
        _ => return None,
    })
}

fn id_of(document: &Value) -> Option<&Value> {
    document.as_object()?.get("id")
}

struct Reference<'a> {
    id: &'a Value,
    relation_to: &'a Value,
}

fn reference(value: &Value) -> Option<Result<Reference<'_>, ()>> {
    let value = value.as_object()?;
    let relation_to = value.get("relationTo")?;
    let id = match value.get("value")? {
        Value::Object(document) => document.get("id"),
        id => Some(id),
    };
    let id = id.filter(|id| !id.is_null()).ok_or(());
    Some(id.map(|id| Reference { id, relation_to }))
}

fn export_reference(args: FieldTransformArgs, path: &str) -> Option<Value> {
    match (reference(args.value), args.format) {
        (None, Format::Json) => None,
        (None, Format::Csv) | (Some(Err(())), _) => Some(Value::Null),
        (Some(Ok(reference)), Format::Json) => Some(reference.to_json()),
        (Some(Ok(reference)), Format::Csv) => {
            reference.write_to(args.sibling_data, path);
            Some(Value::Null)
        }
    }
}

fn export_ids(args: FieldTransformArgs, path: &str) -> Option<Value> {
    let ids = args.value.as_array()?.iter().map(|value| match value {
        Value::Object(document) => document.get("id").unwrap_or(&Value::Null),
        id => id,
    });
    match args.format {
        Format::Json => Some(ids.filter(|id| !id.is_null()).cloned().collect()),
        Format::Csv => {
            for (index, id) in ids.enumerate() {
                args.sibling_data
                    .insert(format!("{path}_{index}_id"), id.clone());
            }
            Some(Value::Null)
        }
    }
}

fn export_references(args: FieldTransformArgs, path: &str) -> Option<Value> {
    let references = args.value.as_array()?.iter().enumerate();
    let references = references.filter_map(|(index, value)| Some((index, reference(value)?.ok()?)));
    match args.format {
        Format::Json => Some(
            references
                .map(|(_, reference)| reference.to_json())
                .collect(),
        ),
        Format::Csv => {
            for (index, reference) in references {
                reference.write_to(args.sibling_data, &format!("{path}_{index}"));
            }
            Some(Value::Null)
        }
    }
}

impl Reference<'_> {
    fn to_json(&self) -> Value {
        json!({ "relationTo": self.relation_to, "value": self.id })
    }

    fn write_to(&self, row: &mut Document, path: &str) {
        row.insert(format!("{path}_id"), self.id.clone());
        row.insert(format!("{path}_relationTo"), self.relation_to.clone());
    }
}

pub(super) fn write_reference(row: &mut Document, path: &str, value: &Value) -> bool {
    let Some(Ok(reference)) = reference(value).filter(|_| value["value"].is_object()) else {
        return false;
    };
    reference.write_to(row, path);
    true
}

fn import_transform(field: &Field, _: &str) -> Option<Transform> {
    if let Some(own) = own_transform(field).and_then(|own| own.before_import.clone()) {
        return Some(own);
    }
    let change: fn(&Value) -> Option<Value> = match &field.kind {
        FieldKind::Number(number) if !number.has_many => |value| match value {
            Value::String(text) => {
                let number = parse_float(text);
                (!number.is_nan()).then(|| js_number(number))
            }
            value => Some(value.clone()),
        },
        FieldKind::Checkbox(_) => |value| {
            Some(match value {
                Value::String(text) => (text.to_lowercase() == "true" || text == "1").into(),
                value => value.is_truthy().into(),
            })
        },
        FieldKind::Date(_) => |value| {
            let time = time_of(value);
            Some(match iso_date(time) {
                Some(date) if !value.is_string() => date.into(),
                _ => value.clone(),
            })
        },
        FieldKind::Json(_) | FieldKind::RichText(_) => |value| {
            Some(match value {
                Value::String(text) => parse_json(text).unwrap_or_else(|_| value.clone()),
                value => value.clone(),
            })
        },
        _ => return None,
    };
    Some(Transform::new(move |args: FieldTransformArgs| {
        let is_empty = args.value.is_null() || args.value == "";
        (!is_empty).then(|| change(args.value)).flatten()
    }))
}

pub(super) struct FieldTransforms<'a> {
    pub config: &'a SanitizedConfig,
    pub format: Format,
    pub hook: &'static str,
    pub transforms: &'a Transforms,
}

impl FieldTransforms<'_> {
    pub(super) fn apply(&self, data: Document, fields: &[FlattenedField]) -> Document {
        if self.transforms.is_empty() {
            return data;
        }
        self.apply_to(&data, fields, "", "", &data)
    }

    fn apply_to(
        &self,
        siblings: &Document,
        fields: &[FlattenedField],
        path: &str,
        schema_path: &str,
        data: &Document,
    ) -> Document {
        let mut result = siblings.clone();
        for field in fields {
            let Some(name) = field.name() else {
                continue;
            };
            let path = join(path, name);
            let schema_path = join(schema_path, name);
            if let Some(transform) = self.transforms.get(&schema_path)
                && let Some(value) = result.get(name).cloned()
            {
                let args = FieldTransformArgs {
                    column_name: &path,
                    data,
                    format: self.format,
                    sibling_data: &mut result,
                    sibling_doc: siblings,
                    value: &value,
                };
                match transform.call(args) {
                    Ok(None) => {}
                    Ok(Some(value)) => {
                        result.insert(name.into(), value);
                    }
                    Err(error) => log_failure(self.hook, &path, "original value", &error),
                }
            }
            match (&field.kind, result.get_mut(name)) {
                (FieldKind::Group(_) | FieldKind::Tab(_), Some(Value::Object(group))) => {
                    *group = self.apply_to(group, &field.fields, &path, &schema_path, data);
                }
                (FieldKind::Array(_), Some(Value::Array(rows))) => {
                    for (index, row) in rows.iter_mut().enumerate() {
                        if let Value::Object(row) = row {
                            let path = format!("{path}_{index}");
                            *row = self.apply_to(row, &field.fields, &path, &schema_path, data);
                        }
                    }
                }
                (FieldKind::Blocks(_), Some(Value::Array(rows))) => {
                    for (index, row) in rows.iter_mut().enumerate() {
                        if let Value::Object(row) = row
                            && let Some(slug) = row.get("blockType").and_then(Value::as_str)
                        {
                            let is_own = |block: &&Arc<FlattenedBlock>| block.slug == slug;
                            let block = self.config.block(slug);
                            let block = block.or_else(|| inline_blocks(field).find(is_own));
                            let fields = block.map_or(&[][..], |block| &block.flattened_fields);
                            let path = format!("{path}_{index}_{slug}");
                            let schema_path = format!("{schema_path}_{slug}");
                            *row = self.apply_to(row, fields, &path, &schema_path, data);
                        }
                    }
                }
                _ => {}
            }
        }
        result
    }
}

pub(super) fn log_failure(hook: &str, path: &str, fallback: &str, error: &impl fmt::Display) {
    log::error(format!(
        "[plugin-import-export] Field-level {hook} hook for \"{path}\" threw — falling back to {fallback}: {error}"
    ));
}

pub(super) fn disabled_paths(fields: &[Field]) -> Vec<String> {
    let mut paths = Vec::new();
    collect_disabled(fields, "", &mut paths);
    paths
}

fn collect_disabled(fields: &[Field], parent: &str, paths: &mut Vec<String>) {
    for field in fields {
        let path = match field.name() {
            Some(name) if parent.is_empty() => name.into(),
            Some(name) => format!("{parent}.{name}"),
            None => parent.to_owned(),
        };
        if field.affects_data() && is_disabled(field) {
            paths.push(path);
            continue;
        }
        collect_disabled(field.fields(), &path, paths);
        if let FieldKind::Blocks(blocks) = &field.kind {
            for block in &blocks.blocks {
                if let BlockRef::Block(block) = block {
                    collect_disabled(&block.fields, &path, paths);
                }
            }
        }
    }
}

pub(super) fn without_disabled(mut document: Document, disabled: &[String]) -> Document {
    for path in disabled {
        remove(&mut document, path);
    }
    document
}

fn remove(document: &mut Document, path: &str) {
    let Some((name, rest)) = path.split_once('.') else {
        document.shift_remove(path);
        return;
    };
    match document.get_mut(name) {
        Some(Value::Object(child)) => remove(child, rest),
        Some(Value::Array(rows)) => {
            for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                remove(row, rest);
            }
        }
        _ => {}
    }
}
