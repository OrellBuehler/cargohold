use std::sync::{Arc, Mutex};

use cargohold_contracts::{
    BeforeValidateFields, BoxFuture, Document, DocumentRef, Editor, Entity, EntityConfig, Error,
    Field, FieldAccessArgs, FieldError, FieldHookArgs, FieldKind, FieldOperation, NodeHookArgs,
    NodeStage, Req, Result, RichTextArgs, ValidatedFields, Value, document,
};
use cargohold_fields::js::{is_truthy, to_text};

use super::{
    access_args, hook_args, nodes,
    paths::Paths,
    rich_text_args,
    state::{Place, Shared, child_ref, lock, rows, stored_block, stored_row, strip_rows},
    values::{default_value, find_block, sanitize, unflatten},
};
use crate::join::{join_all, tick};

struct Walk<'a> {
    req: &'a Req,
    args: &'a BeforeValidateFields,
    doc: Arc<Document>,
    keeps_missing: bool,
    denied: Mutex<Vec<String>>,
}

struct Level<'a> {
    fields: &'a [Field],
    paths: Paths,
    data: Place,
    doc: DocumentRef,
    block: Option<Place>,
    is_localized: bool,
}

pub(super) async fn run(req: &Req, mut args: BeforeValidateFields) -> Result<ValidatedFields> {
    let data = Shared::new(std::mem::take(&mut args.data));
    let walk = Walk {
        req,
        args: &args,
        doc: args.doc.clone().unwrap_or_default(),
        keeps_missing: is_restoring(req),
        denied: Mutex::default(),
    };
    walk.level(Level {
        fields: args.entity.fields(),
        paths: Paths::default(),
        data: Place::root(&data),
        doc: DocumentRef::new(walk.doc.clone()),
        block: None,
        is_localized: false,
    })
    .await?;
    Ok(ValidatedFields {
        data: data.take(),
        denied: std::mem::take(&mut lock(&walk.denied)),
    })
}

fn is_restoring(req: &Req) -> bool {
    let flag = req.context.get("isRestoringVersion");
    is_truthy(flag.as_ref())
}

pub(super) fn invalid_block(req: &Req, path: &str, index: usize, kind: &Value) -> FieldError {
    let kind = (!kind.is_null()).then(|| to_text(kind));
    FieldError {
        label: None,
        locale: None,
        message: req.t_with("validation:invalidBlock", &document! { "block": kind }),
        path: format!("{path}.{index}.blockType"),
        table_name: None,
    }
}

pub(super) fn entity_name(entity: &EntityConfig) -> Entity<'_> {
    match entity {
        EntityConfig::Collection(collection) => Entity::Collection(&collection.slug),
        EntityConfig::Global(global) => Entity::Global(&global.slug),
    }
}

pub(super) fn block_type(row: &Document, stored: &DocumentRef) -> Value {
    let kind = row.get("blockType").filter(|kind| is_truthy(Some(kind)));
    kind.or_else(|| stored.get("blockType"))
        .cloned()
        .unwrap_or_default()
}

impl Walk<'_> {
    fn level<'a>(&'a self, level: Level<'a>) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            unflatten(&level.data);
            let fields = level.fields.iter().enumerate();
            join_all(fields.map(|(index, field)| -> BoxFuture<'_, Result<()>> {
                Box::pin(self.field(&level, field, index))
            }))
            .await?;
            Ok(())
        })
    }

    async fn field(&self, level: &Level<'_>, field: &Field, index: usize) -> Result<()> {
        let paths = level.paths.of(field, index);
        let name = field.name().filter(|_| field.affects_data());
        if let Some(name) = name {
            self.value(level, field, name, &paths).await?;
        }
        let is_localized = level.is_localized || field.localized;
        match (&field.kind, name) {
            (FieldKind::Array(array), Some(name)) => {
                strip_rows(&level.data, name);
                let stored = rows(&level.data, name, |row| stored_row(&level.doc, name, row));
                let rows = stored.into_iter().enumerate();
                join_all(rows.map(|(index, doc)| {
                    self.level(Level {
                        fields: &array.fields,
                        paths: paths.row(index, None),
                        data: level.data.row(name, index),
                        doc,
                        block: level.block.clone(),
                        is_localized,
                    })
                }))
                .await?;
            }
            (FieldKind::Blocks(blocks), Some(name)) => {
                strip_rows(&level.data, name);
                let stored = rows(&level.data, name, |row| {
                    let doc = stored_block(&level.doc, name, row);
                    (block_type(row, &doc), doc)
                });
                let mut levels = Vec::with_capacity(stored.len());
                for (index, (kind, doc)) in stored.into_iter().enumerate() {
                    let config = &self.req.cms.config;
                    let Some(block) = find_block(config, &blocks.blocks, &kind) else {
                        let errors = vec![invalid_block(self.req, &paths.path, index, &kind)];
                        let entity = entity_name(&self.args.entity);
                        let id = self.args.id.as_ref();
                        return Err(Error::validation(&self.req.i18n, Some(entity), id, errors));
                    };
                    let data = level.data.row(name, index);
                    data.set("blockType", kind);
                    levels.push(self.level(Level {
                        fields: &block.fields,
                        paths: paths.row(index, Some(&block.slug)),
                        block: Some(data.clone()),
                        data,
                        doc,
                        is_localized,
                    }));
                }
                join_all(levels).await?;
            }
            (FieldKind::RichText(text), Some(name)) => {
                let Some(editor) = &text.editor else {
                    return Ok(());
                };
                let args = RichTextArgs {
                    value: level.data.get(name),
                    operation: Some(self.args.operation),
                    parent_is_localized: level.is_localized,
                    data: Some(level.data.snapshot()),
                    sibling_data: level.data.reference(),
                    original_doc: Some(self.doc.clone()),
                    previous_value: level.data.get(name),
                    draft: self.args.draft,
                    override_access: self.args.override_access,
                    ..rich_text_args(self.req, &self.args.entity, field, &paths)
                };
                let node_args = nodes::hook_args(self.req, &args);
                let before = args.previous_value.clone();
                if let Some(value) = editor.before_validate(args).await? {
                    level.data.set(name, value);
                }
                self.nodes(level, field, &paths, editor, before.as_ref(), node_args)
                    .await?;
            }
            (FieldKind::Group(_) | FieldKind::Tab(_), Some(name)) => {
                let is_list = level
                    .data
                    .with(name, |value| value.is_some_and(Value::is_array));
                level.data.fill_object(name);
                self.level(Level {
                    fields: field.fields(),
                    paths: paths.inside(field, &level.paths),
                    data: level.data.child(name),
                    doc: child_ref(&level.doc, name),
                    block: level.block.clone(),
                    is_localized,
                })
                .await?;
                if is_list {
                    level.data.set(name, Document::new());
                }
            }
            _ if !field.fields().is_empty() => {
                self.level(Level {
                    fields: field.fields(),
                    paths: paths.inside(field, &level.paths),
                    data: level.data.clone(),
                    doc: level.doc.clone(),
                    block: level.block.clone(),
                    is_localized,
                })
                .await?;
            }
            _ => {}
        }
        Ok(())
    }

    async fn nodes(
        &self,
        level: &Level<'_>,
        field: &Field,
        paths: &Paths,
        editor: &Editor,
        before: Option<&Value>,
        args: NodeHookArgs,
    ) -> Result<()> {
        if nodes::skips_nested(editor) {
            return Ok(());
        }
        let hooks = editor.node_hooks(NodeStage::BeforeValidate);
        let before = nodes::Known::new(before);
        let value = level.data.child(field.name().unwrap_or_default());
        for (id, path) in value.read(|value| nodes::ids(Some(value))) {
            let node = value.below(nodes::segments(&path));
            let own_hooks = node.read(|node| nodes::hooks_of(hooks, node));
            if let Some(original) = before.node(&id) {
                let args = NodeHookArgs {
                    original_node: Some(original.clone()),
                    ..args.clone()
                };
                nodes::run(own_hooks, &node, args).await?;
            }
            let config = &self.req.cms.config;
            let Some(fields) = node.read(|node| editor.node_fields(node, config)) else {
                continue;
            };
            let data = node.child("fields");
            self.level(Level {
                fields,
                paths: paths.clone(),
                block: Some(data.clone()),
                data,
                doc: before.fields(&id),
                is_localized: level.is_localized || field.localized,
            })
            .await?;
        }
        Ok(())
    }

    async fn value(
        &self,
        level: &Level<'_>,
        field: &Field,
        name: &str,
        paths: &Paths,
    ) -> Result<()> {
        let data = &level.data;
        let config = &self.req.cms.config;
        let clean = data.with(name, |value| sanitize(field, value?, config));
        if let Some(clean) = clean {
            data.set(name, clean);
        }
        let (doc, stored) = match &self.args.doc_for_hooks {
            Some(doc) if paths.path == "_status" => (doc, DocumentRef::new(doc.clone())),
            _ => (&self.doc, level.doc.clone()),
        };

        let mut fallback = None;
        if !data.has(name) && !self.keeps_missing {
            fallback = Some(self.fallback(level, field, name, true).await?);
        }

        for hook in &field.hooks.before_validate {
            let value = data.get(name);
            let output = hook
                .call(FieldHookArgs {
                    value: value.or_else(|| fallback.clone().flatten()),
                    operation: Some(self.args.operation),
                    data: Some(data.snapshot()),
                    sibling_data: data.reference(),
                    block_data: level.block.as_ref().map(Place::reference),
                    original_doc: Some(doc.clone()),
                    previous_value: stored.get(name).cloned(),
                    previous_sibling_doc: Some(stored.clone()),
                    draft: self.args.draft,
                    override_access: self.args.override_access,
                    ..hook_args(self.req, &self.args.entity, field, level.fields, paths)
                })
                .await?;
            data.apply(name, output).await;
        }

        let rule = match self.args.operation {
            FieldOperation::Create => &field.access.create,
            FieldOperation::Read => &field.access.read,
            FieldOperation::Update => &field.access.update,
            FieldOperation::Validate => &field.access.validate,
        };
        let mut is_allowed = true;
        if let Some(rule) = rule {
            if !self.args.override_access {
                is_allowed = rule
                    .call(FieldAccessArgs {
                        id: self.args.id.clone(),
                        data: Some(data.snapshot()),
                        doc: Some(doc.clone()),
                        sibling_data: Some(data.reference()),
                        block_data: level.block.as_ref().map(Place::reference),
                        ..access_args(self.req, &self.args.entity)
                    })
                    .await?;
            }
            tick().await;
        }
        if !is_allowed {
            data.remove(name);
            lock(&self.denied).push(paths.path.clone());
        }

        if !data.has(name) && !self.keeps_missing {
            let uses_doc = is_allowed || self.args.operation != FieldOperation::Create;
            let value = match fallback {
                Some(value) if uses_doc => value,
                _ => self.fallback(level, field, name, uses_doc).await?,
            };
            if let Some(value) = value {
                data.set(name, value);
            }
        }
        Ok(())
    }

    async fn fallback(
        &self,
        level: &Level<'_>,
        field: &Field,
        name: &str,
        uses_doc: bool,
    ) -> Result<Option<Value>> {
        let mut value = level.doc.get(name).filter(|_| uses_doc).cloned();
        if value.is_none() && field.default_value.is_some() {
            value = default_value(field, self.req).await?;
            tick().await;
        }
        tick().await;
        Ok(value)
    }
}
