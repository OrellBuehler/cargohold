use std::sync::{Arc, Mutex, PoisonError};

use cargohold_contracts::{
    BoxFuture, ConditionArgs, DefaultValue, DefaultValueArgs, Document, DocumentRef, EntityConfig,
    Error, Field, FieldAccessArgs, FieldKind, FieldOperation, PathSegment, Req, Result, Toggle,
    ValidateArgs, ValidateEvent, Validity, Value,
};
use cargohold_fields::{find_block, invalid_blocks, validate};
use cargohold_hooks::{join_all, tick};
use tracing::error;

type Paths = Arc<Mutex<Vec<String>>>;

struct Form<'a> {
    options: &'a ValidateArgs,
    entity: Option<EntityConfig>,
    states: Mutex<Vec<Paths>>,
}

struct Level<'a> {
    fields: &'a [Field],
    path: String,
    index: String,
    data: DocumentRef,
    block: DocumentRef,
    parents: Vec<Paths>,
}

fn add(paths: &Paths, path: &str) {
    let mut paths = paths.lock().unwrap_or_else(PoisonError::into_inner);
    if !paths.iter().any(|own| own == path) {
        paths.push(path.into());
    }
}

fn join(parent: &str, separator: char, name: &str) -> String {
    match parent {
        "" => name.into(),
        parent => format!("{parent}{separator}{name}"),
    }
}

fn segments(path: &str) -> Vec<PathSegment> {
    let segments = path.split('.').filter(|segment| !segment.is_empty());
    segments
        .map(|segment| match segment.parse::<usize>() {
            Ok(index) => index.into(),
            Err(_) => segment.into(),
        })
        .collect()
}

fn below(data: &DocumentRef, path: impl IntoIterator<Item = PathSegment>) -> DocumentRef {
    let own = data.path().iter().cloned();
    DocumentRef::at_path(data.root().clone(), own.chain(path))
}

fn is_left_out(field: &Field) -> bool {
    field.hidden
        || match &field.admin.disabled {
            Toggle::Enabled(disabled) => {
                disabled.field == Some(true) || *disabled == Default::default()
            }
            _ => false,
        }
}

pub(crate) async fn fill_defaults(req: &Req, fields: &[Field], data: &mut Document) {
    for field in fields {
        fill(req, field, data).await;
    }
}

fn fill<'a>(req: &'a Req, field: &'a Field, data: &'a mut Document) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        let name = field.name().filter(|_| field.affects_data());
        if let (Some(name), Some(default)) = (name, &field.default_value)
            && !data.contains_key(name)
        {
            let value = match default {
                DefaultValue::Value(value) => Ok(Some(value.clone())),
                DefaultValue::Function(function) => {
                    function.call(DefaultValueArgs { req: req.clone() }).await
                }
            };
            match value {
                Ok(Some(value)) => {
                    data.insert(name.into(), value);
                }
                Ok(None) => {}
                Err(error) => error!("Error calculating default value for field: {name}: {error}"),
            }
        }
        match (&field.kind, name) {
            (FieldKind::Array(kind), Some(name)) => {
                let rows = data.get_mut(name).and_then(Value::as_array_mut);
                for row in rows.into_iter().flatten().filter_map(Value::as_object_mut) {
                    fill_defaults(req, &kind.fields, row).await;
                }
            }
            (FieldKind::Blocks(kind), Some(name)) => {
                let rows = data.get_mut(name).and_then(Value::as_array_mut);
                for row in rows.into_iter().flatten().filter_map(Value::as_object_mut) {
                    if let Some(block) = find_block(&req.cms.config, &kind.blocks, row) {
                        fill_defaults(req, &block.fields, row).await;
                    }
                }
            }
            (FieldKind::Group(_) | FieldKind::Tab(_), Some(name)) => {
                let group = data.entry(name).or_insert(Value::Null);
                if !group.is_object() {
                    *group = Document::new().into();
                }
                if let Value::Object(group) = group {
                    fill_defaults(req, field.fields(), group).await;
                }
            }
            _ => fill_defaults(req, field.fields(), data).await,
        }
    })
}

pub(crate) async fn invalid_paths(
    options: &ValidateArgs,
    entity: Option<EntityConfig>,
    fields: &[Field],
    data: Option<&Value>,
) -> Result<Vec<String>> {
    let own = data.and_then(Value::as_object).cloned().unwrap_or_default();
    let mut data = own.clone();
    fill_defaults(&options.req, fields, &mut data).await;
    let form = Form {
        options,
        entity,
        states: Mutex::default(),
    };
    form.level(Level {
        fields,
        path: String::new(),
        index: String::new(),
        data: data.into(),
        block: own.into(),
        parents: Vec::new(),
    })
    .await?;
    let states = form.states.into_inner();
    let mut invalid: Vec<String> = Vec::new();
    for paths in states.unwrap_or_else(PoisonError::into_inner) {
        for path in &*paths.lock().unwrap_or_else(PoisonError::into_inner) {
            if !invalid.contains(path) {
                invalid.push(path.clone());
            }
        }
    }
    Ok(invalid)
}

impl Form<'_> {
    fn level<'a>(&'a self, level: Level<'a>) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let fields = level.fields.iter().enumerate();
            join_all(fields.map(|(index, field)| -> BoxFuture<'_, Result<()>> {
                Box::pin(self.field(&level, field, index))
            }))
            .await?;
            Ok(())
        })
    }

    fn operation(&self) -> FieldOperation {
        self.options.operation.unwrap_or(FieldOperation::Update)
    }

    async fn field(&self, level: &Level<'_>, field: &Field, index: usize) -> Result<()> {
        let (path, index) = match field.name() {
            Some(name) => (join(&level.path, '.', name), String::new()),
            None => {
                let index = join(&level.index, '-', &index.to_string());
                (join(&level.path, '.', &format!("_index-{index}")), index)
            }
        };
        let passes = field.admin.condition.as_ref().is_none_or(|condition| {
            condition.call(ConditionArgs {
                data: self.options.data.clone(),
                sibling_data: level.data.clone(),
                block_data: Some(level.block.clone()),
                operation: self.operation(),
                path: segments(&path),
                user: self.options.req.user.clone(),
            })
        });
        if !passes {
            return Ok(());
        }
        match field.name().filter(|_| field.affects_data()) {
            Some(name) if matches!(field.kind, FieldKind::Tab(_)) => {
                self.level(Level {
                    fields: field.fields(),
                    path,
                    index,
                    data: below(&level.data, [name.into()]),
                    block: level.block.clone(),
                    parents: level.parents.clone(),
                })
                .await
            }
            Some(_) if is_left_out(field) => Ok(()),
            Some(name) => self.value(level, field, name, path).await,
            None if field.fields().is_empty() => Ok(()),
            None => {
                self.level(Level {
                    fields: field.fields(),
                    path: level.path.clone(),
                    index,
                    data: level.data.clone(),
                    block: level.block.clone(),
                    parents: level.parents.clone(),
                })
                .await
            }
        }
    }

    async fn is_readable(&self, level: &Level<'_>, field: &Field) -> Result<bool> {
        let (Some(rule), Some(entity)) = (&field.access.read, &self.entity) else {
            return Ok(true);
        };
        let is_readable = rule.call(FieldAccessArgs {
            req: self.options.req.clone(),
            entity: entity.clone(),
            id: self.options.id.clone(),
            data: Some(self.options.data.clone()),
            doc: None,
            sibling_data: Some(level.data.clone()),
            block_data: Some(level.block.clone()),
        });
        is_readable.await
    }

    async fn value(
        &self,
        level: &Level<'_>,
        field: &Field,
        name: &str,
        path: String,
    ) -> Result<()> {
        if !self.is_readable(level, field).await? {
            return Ok(());
        }
        let args = ValidateArgs {
            value: level.data.get(name).cloned(),
            req: self.options.req.clone(),
            field: field.clone(),
            entity: self.entity.clone(),
            id: self.options.id.clone(),
            operation: Some(self.operation()),
            event: Some(ValidateEvent::Change),
            override_access: false,
            path: segments(&path),
            previous_value: None,
            preferences: self.options.preferences.clone(),
            data: self.options.data.clone(),
            sibling_data: level.data.clone(),
            block_data: Some(level.block.clone()),
        };
        let own = Paths::default();
        let add_everywhere = |path: &str| {
            for paths in &level.parents {
                add(paths, path);
            }
            add(&own, path);
        };
        let is_valid = match validate(args.clone()).await {
            Ok(validity) => validity == Validity::Valid,
            Err(error) if error.is("NotImplemented") => return Err(error),
            Err(error) => {
                error!("Error validating field at path: {path}: {error}");
                false
            }
        };
        tick().await;
        if !is_valid {
            add_everywhere(&path);
        }
        let parents = || {
            let mut parents = level.parents.clone();
            parents.push(own.clone());
            parents
        };
        match &field.kind {
            FieldKind::Array(kind) => {
                let count = args.value.as_ref().and_then(Value::as_array);
                join_all((0..count.map_or(0, Vec::len)).map(|index| {
                    self.level(Level {
                        fields: &kind.fields,
                        path: format!("{path}.{index}"),
                        index: String::new(),
                        data: below(&level.data, [name.into(), index.into()]),
                        block: level.block.clone(),
                        parents: parents(),
                    })
                }))
                .await?;
            }
            FieldKind::Blocks(kind) => {
                let refused = invalid_blocks(&args).await?;
                let rows = args.value.as_ref().and_then(Value::as_array);
                let mut levels = Vec::new();
                for (index, row) in rows.into_iter().flatten().enumerate() {
                    let slug = row.get("blockType").and_then(Value::as_str);
                    let config = &self.options.req.cms.config;
                    let block = row
                        .as_object()
                        .and_then(|row| find_block(config, &kind.blocks, row));
                    let Some(block) = block else {
                        return Err(Error::internal(format!(
                            "Block with type \"{}\" was found in block data, but no block with that type is defined in the config for field with schema path {path}.",
                            slug.unwrap_or("undefined")
                        )));
                    };
                    if refused.iter().any(|refused| Some(refused.as_str()) == slug) {
                        add_everywhere(&format!("{path}.{index}.id"));
                        let mut own = own.lock().unwrap_or_else(PoisonError::into_inner);
                        own.retain(|own| *own != path);
                    }
                    let row = below(&level.data, [name.into(), index.into()]);
                    levels.push(self.level(Level {
                        fields: &block.fields,
                        path: format!("{path}.{index}"),
                        index: String::new(),
                        data: row.clone(),
                        block: row,
                        parents: parents(),
                    }));
                }
                join_all(levels).await?;
            }
            FieldKind::Group(_) => {
                self.finish(&own);
                self.level(Level {
                    fields: field.fields(),
                    path,
                    index: String::new(),
                    data: below(&level.data, [name.into()]),
                    block: level.block.clone(),
                    parents: parents(),
                })
                .await?;
                return Ok(());
            }
            FieldKind::Relationship(_) | FieldKind::Upload(_) | FieldKind::RichText(_) => {
                tick().await;
                tick().await;
            }
            _ => {}
        }
        self.finish(&own);
        Ok(())
    }

    fn finish(&self, paths: &Paths) {
        let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        states.push(paths.clone());
    }
}
