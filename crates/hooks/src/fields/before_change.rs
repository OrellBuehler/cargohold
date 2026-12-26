use std::sync::{Arc, Mutex};

use cargohold_contracts::{
    BeforeChangeFields, BlockRef, BoxFuture, ChangedFields, ConditionArgs, Document, DocumentRef,
    Editor, Error, Field, FieldError, FieldHookArgs, FieldKind, FieldOperation, Label, Locale,
    LocaleConfig, Localization, NodeHookArgs, NodeStage, Req, Result, RichTextArgs, ValidateArgs,
    ValidateEvent, Validity, Value, document, json,
};
use cargohold_fields::{invalid_blocks, js::to_text, validate};

use super::{
    before_validate::{block_type, entity_name, invalid_block},
    hook_args, nodes,
    paths::Paths,
    rich_text_args,
    state::{Place, Shared, child_ref, empty_ref, lock, rows, stored_block, stored_row},
    values::{find_block, float, label_path, label_text, merge, pick_locale},
};
use crate::join::{join_all, tick};

struct Walk<'a> {
    req: &'a Req,
    args: &'a BeforeChangeFields,
    data: Arc<Merged>,
    errors: Mutex<Vec<FieldError>>,
    locales: Mutex<Vec<MergeLocales>>,
}

struct MergeLocales {
    data: Place,
    name: String,
    stored: DocumentRef,
}

struct Merged {
    data: Place,
    doc: DocumentRef,
    cache: Mutex<Option<(u64, Arc<Document>)>>,
}

impl Merged {
    fn new(data: Place, doc: DocumentRef) -> Self {
        Self {
            data,
            doc,
            cache: Mutex::default(),
        }
    }

    fn get(&self) -> Arc<Document> {
        let version = self.data.version();
        let mut cache = lock(&self.cache);
        if let Some((cached, merged)) = &*cache
            && *cached == version
        {
            return merged.clone();
        }
        let merged = Arc::new(self.data.read(|data| merge(&self.doc, data)));
        *cache = Some((version, merged.clone()));
        merged
    }
}

struct Level<'a> {
    fields: &'a [Field],
    paths: Paths,
    data: Place,
    doc: DocumentRef,
    stored: DocumentRef,
    merged: Arc<Merged>,
    block: Option<(Place, &'a [Field])>,
    label: String,
    is_localized: bool,
    skips_nodes: bool,
    skips_validation: bool,
}

pub(super) async fn run(req: &Req, mut args: BeforeChangeFields) -> Result<ChangedFields> {
    req.context
        .set("_isNewDoc", args.doc_with_locales.is_empty());
    let data = Shared::new(std::mem::take(&mut args.data));
    let place = Place::root(&data);
    let doc = DocumentRef::new(args.doc.clone());
    let merged = Arc::new(Merged::new(place.clone(), doc.clone()));
    let walk = Walk {
        req,
        args: &args,
        data: merged.clone(),
        errors: Mutex::default(),
        locales: Mutex::default(),
    };
    walk.level(Level {
        fields: args.entity.fields(),
        paths: Paths::default(),
        merged,
        data: place,
        doc,
        stored: DocumentRef::new(args.doc_with_locales.clone()),
        block: None,
        label: String::new(),
        is_localized: false,
        skips_nodes: false,
        skips_validation: args.skip_validation,
    })
    .await?;

    let errors = std::mem::take(&mut *lock(&walk.errors));
    if !errors.is_empty() {
        let entity = Some(entity_name(&args.entity));
        return Err(Error::validation(
            &req.i18n,
            entity,
            args.id.as_ref(),
            errors,
        ));
    }

    let locales = std::mem::take(&mut *lock(&walk.locales));
    let mut data_for_locale = None;
    if let Some(localization) = &req.cms.config.localization
        && !locales.is_empty()
    {
        data_for_locale = Some(Document::clone(&data.snapshot()));
        for field in locales.into_iter().rev() {
            field.run(localization, req.locale.as_ref());
        }
    }
    let mut data = data.take();
    if args.operation == FieldOperation::Update {
        data.retain(|key, _| !key.starts_with('$'));
    }
    Ok(ChangedFields {
        data,
        data_for_locale,
    })
}

impl MergeLocales {
    fn run(self, localization: &Localization, locale: Option<&Locale>) {
        let mut submitted = self.data.get(&self.name);
        let is_all = locale == Some(&Locale::All);
        let mut values = Document::new();
        for LocaleConfig { code, .. } in &localization.locales {
            let new = match &mut submitted {
                Some(Value::Object(submitted)) if is_all => submitted.shift_remove(code),
                submitted if locale.and_then(Locale::code) == Some(code) => {
                    if let Some(value) = submitted.take() {
                        values.insert(code.clone(), value);
                    }
                    continue;
                }
                _ => None,
            };
            let stored = || self.stored.get(&self.name)?.get(code).cloned();
            if let Some(value) = new.or_else(stored) {
                values.insert(code.clone(), value);
            }
        }
        if !values.is_empty() {
            self.data.set(&self.name, values);
        }
    }
}

fn has_wrong_shape(field: &Field, value: &Value) -> bool {
    match &field.kind {
        FieldKind::Array(_) | FieldKind::Blocks(_) => {
            !value.is_null() && !value.is_array() && !value.is_number()
        }
        FieldKind::Number(kind) => value.is_object() || value.is_array() && !kind.has_many,
        FieldKind::Relationship(_) | FieldKind::Upload(_) if field.has_many() => {
            let Some(link) = value.as_object() else {
                return false;
            };
            let relation = field.relation_to().filter(|to| to.is_polymorphic());
            let collections = relation.map_or(&[][..], |relation| relation.collections());
            let slug = link.get("relationTo").and_then(Value::as_str);
            let is_known = collections.iter().any(|known| Some(known.as_str()) == slug);
            let id = link.get("value");
            !is_known || link.len() != 2 || !id.is_some_and(|id| id.is_string() || id.is_number())
        }
        _ => false,
    }
}

impl Walk<'_> {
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

    async fn field(&self, level: &Level<'_>, field: &Field, index: usize) -> Result<()> {
        let paths = level.paths.of(field, index);
        let name = field.name().filter(|_| field.affects_data());
        let mut skips_validation = level.skips_validation
            || name.is_some() && self.is_outside_scope(&paths)
            || !self.passes_condition(level, field, &paths);
        if let Some(name) = name {
            let locale = self.req.locale.as_ref();
            let localization = self.req.cms.config.localization.as_ref();
            let is_localized = field.localized && !level.is_localized && localization.is_some();
            let is_default_locale = localization.is_none_or(|localization| {
                locale.is_none_or(|locale| locale.as_str() == localization.default_locale)
            });
            if is_localized
                && !is_default_locale
                && !self.args.is_validation
                && self.args.operation != FieldOperation::Validate
                && matches!(field.kind, FieldKind::Array(_) | FieldKind::Blocks(_))
                && level.data.with(name, |value| value == Some(&Value::Null))
            {
                skips_validation = true;
            }
            if !self.args.skip_hooks {
                self.run_hooks(level, field, name, &paths).await?;
            }
            let is_wrong = level.data.with(name, |value| {
                value.is_some_and(|value| has_wrong_shape(field, value))
            });
            if is_wrong {
                let message = self.req.t("validation:invalidInput");
                self.fail(self.own_label(level, field), message, paths.path);
                return Ok(());
            }
            if !skips_validation {
                self.validate(level, field, name, &paths, is_localized)
                    .await?;
            }
            if is_localized {
                lock(&self.locales).push(MergeLocales {
                    data: level.data.clone(),
                    name: name.into(),
                    stored: level.stored.clone(),
                });
            }
        }
        self.nested(level, field, name, paths, skips_validation)
            .await
    }

    async fn nested(
        &self,
        level: &Level<'_>,
        field: &Field,
        name: Option<&str>,
        paths: Paths,
        skips_validation: bool,
    ) -> Result<()> {
        let i18n = &self.req.i18n;
        let is_localized = level.is_localized || field.localized;
        let is_hidden = matches!(field.label, Some(Label::Hidden));
        let own_label = |fallback| label_text(field.label.as_ref(), fallback, i18n);
        let label_below = |label: &str| {
            if is_hidden {
                level.label.clone()
            } else {
                label_path(&level.label, label)
            }
        };
        match (&field.kind, name) {
            (FieldKind::Array(array), Some(name)) => {
                let stored = rows(&level.data, name, |row| {
                    let doc = stored_row(&level.doc, name, row);
                    (doc, stored_row(&level.stored, name, row))
                });
                let label = own_label(Some(name));
                let rows = stored.into_iter().enumerate();
                join_all(rows.map(|(index, (doc, stored))| {
                    let data = level.data.row(name, index);
                    self.level(Level {
                        fields: &array.fields,
                        paths: paths.row(index, None),
                        merged: Arc::new(Merged::new(data.clone(), doc.clone())),
                        data,
                        doc,
                        stored,
                        block: level.block.clone(),
                        label: label_below(&format!("{label} {}", index + 1)),
                        is_localized,
                        skips_nodes: level.skips_nodes,
                        skips_validation,
                    })
                }))
                .await?;
            }
            (FieldKind::Blocks(blocks), Some(name)) => {
                let stored = rows(&level.data, name, |row| {
                    let doc = stored_block(&level.doc, name, row);
                    let stored = stored_block(&level.stored, name, row);
                    (block_type(row, &doc), doc, stored)
                });
                let mut levels = Vec::with_capacity(stored.len());
                for (index, (kind, doc, stored)) in stored.into_iter().enumerate() {
                    let config = &self.req.cms.config;
                    let Some(block) = find_block(config, &blocks.blocks, &kind) else {
                        let error = invalid_block(self.req, &paths.path, index, &kind);
                        lock(&self.errors).push(error);
                        continue;
                    };
                    let data = level.data.row(name, index);
                    levels.push(self.level(Level {
                        fields: &block.fields,
                        paths: paths.row(index, Some(&block.slug)),
                        merged: Arc::new(Merged::new(data.clone(), doc.clone())),
                        block: Some((data.clone(), &block.fields)),
                        data,
                        doc,
                        stored,
                        label: label_below(&self.block_label(field, &blocks.blocks, index, &kind)),
                        is_localized,
                        skips_nodes: level.skips_nodes,
                        skips_validation,
                    }));
                }
                join_all(levels).await?;
            }
            (FieldKind::Point(_), Some(name)) => {
                let point = level.data.with(name, |value| {
                    let coordinate = |value: Option<&Value>| match value {
                        None => Some(Value::Null),
                        Some(Value::Null) => None,
                        Some(value) if value.is_number() => Some(value.clone()),
                        Some(value) => Some(float(&to_text(value))),
                    };
                    let list = value?.as_array()?;
                    if let [Value::Null, Value::Null] = list.as_slice() {
                        return Some(Value::Null);
                    }
                    let coordinates = [coordinate(list.first())?, coordinate(list.get(1))?];
                    Some(json!({ "type": "Point", "coordinates": coordinates }))
                });
                if let Some(point) = point {
                    level.data.set(name, point);
                }
            }
            (FieldKind::RichText(text), Some(name)) => {
                let Some(editor) = text.editor.as_ref().filter(|_| !self.args.skip_hooks) else {
                    return Ok(());
                };
                let args = RichTextArgs {
                    value: level.data.get(name),
                    operation: Some(self.args.operation),
                    parent_is_localized: level.is_localized,
                    data: Some(level.data.snapshot()),
                    sibling_data: level.data.reference(),
                    original_doc: Some(self.args.doc.clone()),
                    previous_value: level.doc.get(name).cloned(),
                    value_with_locales: level.stored.get(name).cloned(),
                    draft: self.args.draft,
                    override_access: self.args.override_access,
                    skip_validation: skips_validation,
                    field_label_path: label_below(&own_label(Some(name))),
                    ..rich_text_args(self.req, &self.args.entity, field, &paths)
                };
                let label = args.field_label_path.clone();
                let node_args = nodes::hook_args(self.req, &args);
                let change = editor.before_change(args).await?;
                lock(&self.errors).extend(change.errors);
                if let Some(value) = change.value {
                    level.data.set(name, value);
                }
                if !level.skips_nodes {
                    self.nodes(level, field, &paths, editor, label, node_args)
                        .await?;
                }
            }
            (FieldKind::Group(_) | FieldKind::Tab(_), Some(name)) => {
                let is_list = level
                    .data
                    .with(name, |value| value.is_some_and(Value::is_array));
                level.data.fill_object(name);
                let data = level.data.child(name);
                let doc = child_ref(&level.doc, name);
                let known = if is_list { empty_ref() } else { doc.clone() };
                self.level(Level {
                    fields: field.fields(),
                    paths: paths.inside(field, &level.paths),
                    merged: Arc::new(Merged::new(data.clone(), known)),
                    data,
                    doc,
                    stored: child_ref(&level.stored, name),
                    block: level.block.clone(),
                    label: label_below(&own_label(Some(name))),
                    is_localized,
                    skips_nodes: level.skips_nodes,
                    skips_validation,
                })
                .await?;
            }
            _ if !field.fields().is_empty() => {
                let label = match &field.kind {
                    FieldKind::Collapsible(_) | FieldKind::Group(_) => {
                        label_below(&own_label(Some(field.kind.type_name())))
                    }
                    FieldKind::Row(_) => level.label.clone(),
                    _ => label_below(&own_label(None)),
                };
                self.level(Level {
                    fields: field.fields(),
                    paths: paths.inside(field, &level.paths),
                    data: level.data.clone(),
                    doc: level.doc.clone(),
                    stored: level.stored.clone(),
                    merged: level.merged.clone(),
                    block: level.block.clone(),
                    label,
                    is_localized,
                    skips_nodes: level.skips_nodes,
                    skips_validation,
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
        label: String,
        args: NodeHookArgs,
    ) -> Result<()> {
        let name = field.name().unwrap_or_default();
        let hooks = editor.node_hooks(NodeStage::BeforeChange);
        let previous = nodes::Known::new(level.doc.get(name));
        let stored = nodes::Known::new(level.stored.get(name));
        let value = level.data.child(name);
        for (id, path) in value.read(|value| nodes::ids(Some(value))) {
            let node = value.below(nodes::segments(&path));
            let own_hooks = node.read(|node| nodes::hooks_of(hooks, node));
            if !own_hooks.is_empty() {
                let args = NodeHookArgs {
                    original_node: Some(node.read(Document::clone)),
                    previous_node: previous.node(&id).cloned(),
                    node_with_locales: stored.node(&id).cloned(),
                    ..args.clone()
                };
                nodes::run(own_hooks, &node, args).await?;
            }
            let config = &self.req.cms.config;
            let Some(fields) = node.read(|node| editor.node_fields(node, config)) else {
                continue;
            };
            let data = node.child("fields");
            let doc = previous.fields(&id);
            self.level(Level {
                fields,
                paths: paths.clone(),
                merged: Arc::new(Merged::new(data.clone(), doc.clone())),
                block: Some((data.clone(), fields)),
                data,
                doc,
                stored: stored.fields(&id),
                label: label.clone(),
                is_localized: level.is_localized || field.localized,
                skips_nodes: nodes::skips_nested(editor),
                skips_validation: args.skip_validation,
            })
            .await?;
        }
        Ok(())
    }

    fn is_outside_scope(&self, paths: &Paths) -> bool {
        let top = paths.path.split('.').next();
        let scope = self.args.fields_to_validate.as_ref();
        scope.is_some_and(|names| !names.iter().any(|name| Some(name.as_str()) == top))
    }

    fn passes_condition(&self, level: &Level<'_>, field: &Field, paths: &Paths) -> bool {
        field.admin.condition.as_ref().is_none_or(|condition| {
            condition.call(ConditionArgs {
                data: level.data.snapshot(),
                sibling_data: level.data.reference(),
                block_data: level.block.as_ref().map(|(block, _)| block.reference()),
                operation: self.args.operation,
                path: paths.segments(),
                user: self.req.user.clone(),
            })
        })
    }

    async fn run_hooks(
        &self,
        level: &Level<'_>,
        field: &Field,
        name: &str,
        paths: &Paths,
    ) -> Result<()> {
        for hook in &field.hooks.before_change {
            let output = hook
                .call(FieldHookArgs {
                    value: level.data.get(name),
                    operation: Some(self.args.operation),
                    data: Some(level.data.snapshot()),
                    sibling_data: level.data.reference(),
                    block_data: level.block.as_ref().map(|(block, _)| block.reference()),
                    original_doc: Some(self.args.doc.clone()),
                    sibling_doc_with_locales: Some(level.stored.clone()),
                    previous_value: level.doc.get(name).cloned(),
                    previous_sibling_doc: Some(level.doc.clone()),
                    draft: self.args.draft,
                    override_access: self.args.override_access,
                    ..hook_args(self.req, &self.args.entity, field, level.fields, paths)
                })
                .await?;
            level.data.apply(name, output).await;
        }
        Ok(())
    }

    async fn validate(
        &self,
        level: &Level<'_>,
        field: &Field,
        name: &str,
        paths: &Paths,
        is_localized: bool,
    ) -> Result<()> {
        let has_no_check = match &field.kind {
            FieldKind::RichText(text) => text.editor.is_none(),
            FieldKind::Tab(_) => true,
            _ => false,
        };
        if has_no_check && field.validate.is_none() {
            return Ok(());
        }
        let config = &self.req.cms.config;
        let args = ValidateArgs {
            value: level.data.get(name),
            req: self.req.clone(),
            field: field.clone(),
            entity: Some(self.args.entity.clone()),
            id: self.args.id.clone(),
            operation: Some(self.args.operation),
            event: Some(ValidateEvent::Submit),
            override_access: self.args.override_access,
            path: paths.segments(),
            previous_value: level.doc.get(name).cloned(),
            preferences: Some(Arc::new(document! { "fields": {} })),
            data: self.data.get(),
            sibling_data: DocumentRef::new(level.merged.get()),
            block_data: level.block.as_ref().map(|(block, _)| block.reference()),
        };
        let by_locale = match (&args.value, &config.localization) {
            (Some(Value::Object(values)), Some(localization))
                if is_localized
                    && self.req.locale == Some(Locale::All)
                    && !matches!(field.kind, FieldKind::Group(_)) =>
            {
                let locales = localization.locales.iter();
                let values = locales.filter_map(|locale| {
                    let value = values.get(&locale.code)?;
                    Some((locale.code.clone(), value.clone()))
                });
                Some(values.collect::<Vec<_>>())
            }
            _ => None,
        };
        let calls = match by_locale {
            None => vec![(None, args)],
            Some(values) if values.is_empty() => {
                vec![(
                    None,
                    ValidateArgs {
                        value: None,
                        ..args
                    },
                )]
            }
            Some(values) => values
                .into_iter()
                .map(|(locale, value)| {
                    let in_locale = |document: &Document, fields: &[Field], is_localized| {
                        let mut document = document.clone();
                        pick_locale(config, fields, &mut document, &locale, is_localized);
                        document
                    };
                    let previous = args.previous_value.as_ref();
                    let args = ValidateArgs {
                        value: Some(value),
                        req: self.req.with(|req| {
                            req.locale = Some(Locale::Code(locale.clone()));
                        }),
                        previous_value: previous.and_then(|value| value.get(&locale)).cloned(),
                        data: Arc::new(in_locale(&args.data, self.args.entity.fields(), false)),
                        sibling_data: in_locale(
                            &args.sibling_data,
                            level.fields,
                            level.is_localized,
                        )
                        .into(),
                        block_data: level.block.as_ref().map(|(block, fields)| {
                            in_locale(&block.reference(), fields, level.is_localized).into()
                        }),
                        ..args.clone()
                    };
                    (Some(locale), args)
                })
                .collect(),
        };
        for (locale, args) in calls {
            let validity = validate(args.clone()).await?;
            tick().await;
            if let Validity::Invalid(message) = validity {
                if self.fail_blocks(level, field, args).await? {
                    return Ok(());
                }
                let mut label = self.own_label(level, field);
                if let Some(locale) = locale {
                    label = format!("{label} ({locale})");
                }
                self.fail(label, message, paths.path.clone());
                return Ok(());
            }
        }
        Ok(())
    }

    async fn fail_blocks(
        &self,
        level: &Level<'_>,
        field: &Field,
        args: ValidateArgs,
    ) -> Result<bool> {
        let FieldKind::Blocks(blocks) = &field.kind else {
            return Ok(false);
        };
        let args = ValidateArgs {
            value: field.name().and_then(|name| level.data.get(name)),
            data: level.data.snapshot(),
            sibling_data: level.data.reference(),
            ..args
        };
        let invalid = invalid_blocks(&args).await?;
        let rows = args.value.as_ref().and_then(Value::as_array);
        for (index, row) in rows.into_iter().flatten().enumerate() {
            let kind = row.get("blockType").cloned().unwrap_or_default();
            if kind
                .as_str()
                .is_some_and(|kind| invalid.iter().any(|slug| slug == kind))
            {
                let label = if matches!(field.label, Some(Label::Hidden)) {
                    level.label.clone()
                } else {
                    let label = self.block_label(field, &blocks.blocks, index, &kind);
                    label_path(&level.label, &label)
                };
                let vars = document! { "block": kind };
                let message = self.req.t_with("validation:invalidBlock", &vars);
                let path = args
                    .path
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>();
                self.fail(label, message, format!("{}.{index}.id", path.join(".")));
            }
        }
        Ok(!invalid.is_empty())
    }

    fn block_label(
        &self,
        field: &Field,
        blocks: &[BlockRef],
        index: usize,
        kind: &Value,
    ) -> String {
        let i18n = &self.req.i18n;
        let block = find_block(&self.req.cms.config, blocks, kind);
        let labels = block.and_then(|block| block.labels.as_ref());
        format!(
            "{} > {} {} ({})",
            label_text(field.label.as_ref(), field.name(), i18n),
            i18n.t("fields:block"),
            index + 1,
            label_text(labels.map(|labels| &labels.singular), kind.as_str(), i18n)
        )
    }

    fn own_label(&self, level: &Level<'_>, field: &Field) -> String {
        let label = label_text(field.label.as_ref(), field.name(), &self.req.i18n);
        label_path(&level.label, &label)
    }

    fn fail(&self, label: String, message: String, path: String) {
        lock(&self.errors).push(FieldError {
            label: Some(label.into()),
            locale: None,
            message,
            path,
            table_name: None,
        });
    }
}
