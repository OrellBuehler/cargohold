mod date;
pub mod js;
mod json_schema;
mod validate;

pub use date::parse_date;
pub use validate::{
    invalid_blocks, validate, validate_default, validate_password, validate_username,
};

use std::{future::Future, pin::Pin, sync::Arc};

use async_trait::async_trait;
use cargohold_contracts::{
    AfterChangeFields, AfterReadFields, BeforeChangeFields, BeforeValidateFields, ChangedFields,
    DefaultValue, DefaultValueArgs, Document, DocumentExt, DocumentRef, EntityConfig, Error,
    FieldAccessArgs, FieldHook, FieldKind, FieldOperation, FieldPipeline, FlattenedField, Id,
    PathSegment, Req, Result, ValidatedFields, Value, json,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Fields;

type Walk<'a> = Pin<Box<dyn Future<Output = Result<Document>> + Send + 'a>>;

fn store_points(fields: &[FlattenedField], data: &mut Document) {
    for field in fields {
        let Some(value) = field.name().and_then(|name| data.get_mut(name)) else {
            continue;
        };
        match value {
            Value::Object(group) if is_group(field) => store_points(&field.fields, group),
            Value::Array(coordinates) if matches!(field.kind, FieldKind::Point(_)) => {
                *value = json!({ "type": "Point", "coordinates": coordinates });
            }
            _ => {}
        }
    }
}

fn is_group(field: &FlattenedField) -> bool {
    matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_))
}

fn reject_hooks(
    fields: &[FlattenedField],
    hooks: fn(&FlattenedField) -> &[FieldHook],
) -> Result<()> {
    for field in fields {
        if !hooks(field).is_empty() {
            return Err(Error::not_implemented(&format!(
                "a hook on the field {}",
                field.name().unwrap_or_default()
            )));
        }
        reject_hooks(&field.fields, hooks)?;
    }
    Ok(())
}

async fn default_value(field: &FlattenedField, req: &Req) -> Result<Option<Value>> {
    match &field.default_value {
        None => Ok(None),
        Some(DefaultValue::Value(value)) => Ok(Some(value.clone())),
        Some(DefaultValue::Function(function)) => {
            function.call(DefaultValueArgs { req: req.clone() }).await
        }
    }
}

struct Level<'a> {
    req: &'a Req,
    entity: &'a EntityConfig,
    id: Option<&'a Id>,
    path: Vec<PathSegment>,
}

impl Level<'_> {
    fn below(&self, name: &str) -> Self {
        let mut path = self.path.clone();
        path.push(name.into());
        Self { path, ..*self }
    }

    fn access_args(&self, data: &Arc<Document>, doc: &Arc<Document>) -> FieldAccessArgs {
        FieldAccessArgs {
            req: self.req.clone(),
            entity: self.entity.clone(),
            id: self.id.cloned(),
            data: Some(data.clone()),
            doc: Some(doc.clone()),
            sibling_data: Some(DocumentRef::at_path(
                data.clone(),
                self.path.iter().cloned(),
            )),
            block_data: None,
        }
    }
}

struct Write<'a> {
    operation: FieldOperation,
    override_access: bool,
    data: &'a Arc<Document>,
    doc: &'a Arc<Document>,
}

fn before_validate<'a>(
    level: Level<'a>,
    write: &'a Write<'a>,
    fields: &'a [FlattenedField],
    mut data: Document,
) -> Walk<'a> {
    Box::pin(async move {
        for field in fields {
            let Some(name) = field.name() else { continue };
            let access = match write.operation {
                FieldOperation::Create => &field.access.create,
                FieldOperation::Read => &field.access.read,
                FieldOperation::Update => &field.access.update,
                FieldOperation::Validate => &field.access.validate,
            };
            if let Some(access) = access
                && !write.override_access
                && !access
                    .call(level.access_args(write.data, write.doc))
                    .await?
            {
                data.shift_remove(name);
            }
            if is_group(field) {
                let group = match data.get_mut(name).map(Value::take) {
                    Some(Value::Object(group)) => group,
                    _ => Document::new(),
                };
                let group = before_validate(level.below(name), write, &field.fields, group).await?;
                data.insert(name.into(), group.into());
            } else if !data.contains_key(name)
                && let Some(value) = default_value(field, level.req).await?
            {
                data.insert(name.into(), value);
            }
        }
        Ok(data)
    })
}

fn after_read<'a>(
    level: Level<'a>,
    args: &'a AfterReadFields,
    root: &'a Arc<Document>,
    fields: &'a [FlattenedField],
    mut doc: Document,
) -> Walk<'a> {
    Box::pin(async move {
        for field in fields {
            let Some(name) = field.name() else { continue };
            if matches!(field.kind, FieldKind::Point(_)) {
                match doc
                    .get_mut(name)
                    .and_then(|point| point.get_mut("coordinates"))
                {
                    Some(coordinates) => {
                        let coordinates = coordinates.take();
                        doc.insert(name.into(), coordinates);
                    }
                    None => {
                        doc.shift_remove(name);
                    }
                }
            }
            if field.hidden && !args.show_hidden_fields && !(name == "id" && level.path.is_empty())
            {
                doc.shift_remove(name);
                continue;
            }
            if let Some(access) = &field.access.read
                && !args.override_access
                && !access.call(level.access_args(root, root)).await?
            {
                doc.shift_remove(name);
                continue;
            }
            if is_group(field) {
                let group = match doc.get_mut(name).map(Value::take) {
                    Some(Value::Object(group)) => group,
                    _ => Document::new(),
                };
                let group = after_read(level.below(name), args, root, &field.fields, group).await?;
                doc.insert(name.into(), group.into());
            } else if !doc.contains_key(name)
                && let Some(value) = default_value(field, level.req).await?
            {
                doc.insert(name.into(), value);
            }
        }
        Ok(doc)
    })
}

#[async_trait]
impl FieldPipeline for Fields {
    async fn before_validate(
        &self,
        req: Req,
        args: BeforeValidateFields,
    ) -> Result<ValidatedFields> {
        let fields = args.entity.flattened_fields();
        reject_hooks(fields, |field| &field.hooks.before_validate)?;
        let data = Arc::new(args.data);
        let write = Write {
            operation: args.operation,
            override_access: args.override_access,
            data: &data,
            doc: &args.doc.unwrap_or_default(),
        };
        let level = Level {
            req: &req,
            entity: &args.entity,
            id: args.id.as_ref(),
            path: Vec::new(),
        };
        let data = before_validate(level, &write, fields, Document::clone(&data)).await?;
        Ok(ValidatedFields {
            data,
            denied: Vec::new(),
        })
    }

    async fn before_change(&self, _req: Req, args: BeforeChangeFields) -> Result<ChangedFields> {
        if !args.skip_hooks {
            reject_hooks(args.entity.flattened_fields(), |field| {
                &field.hooks.before_change
            })?;
        }
        let mut data = args.data;
        store_points(args.entity.flattened_fields(), &mut data);
        Ok(ChangedFields {
            data,
            data_for_locale: None,
        })
    }

    async fn after_change(&self, _req: Req, args: AfterChangeFields) -> Result<Document> {
        reject_hooks(args.entity.flattened_fields(), |field| {
            &field.hooks.after_change
        })?;
        Ok(args.doc)
    }

    async fn after_read(&self, req: Req, args: AfterReadFields) -> Result<Document> {
        let fields = args.entity.flattened_fields();
        if args.trigger_hooks {
            reject_hooks(fields, |field| &field.hooks.after_read)?;
        }
        if args.select.is_some() {
            return Err(Error::not_implemented("select"));
        }
        let id = args.doc.id();
        let root = Arc::new(args.doc.clone());
        let level = Level {
            req: &req,
            entity: &args.entity,
            id: id.as_ref(),
            path: Vec::new(),
        };
        after_read(level, &args, &root, fields, args.doc.clone()).await
    }
}
