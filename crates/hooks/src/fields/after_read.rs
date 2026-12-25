use std::sync::{Arc, Mutex};

use cargohold_contracts::{
    AfterReadFields, Block, BoxFuture, Document, DocumentExt, Field, FieldAccessArgs,
    FieldHookArgs, FieldKind, FieldOperation, Id, Locale, Req, Result, RichTextArgs, Select,
    SelectMode, Value, Virtual,
};
use cargohold_fields::js::is_truthy;

use super::{
    access_args, hook_args,
    paths::Paths,
    populate::{Population, Populations},
    rich_text_args,
    state::{Place, Shared, lock},
    values::{default_value, find_block},
};
use crate::join::{join_all, tick};

struct Walk<'a> {
    req: &'a Req,
    args: &'a AfterReadFields,
    id: Option<Id>,
    depth: i64,
    current_depth: i64,
    populations: Mutex<Vec<Population>>,
}

#[derive(Clone)]
struct Selected {
    select: Option<Arc<Select>>,
    mode: SelectMode,
}

struct Level<'a> {
    fields: &'a [Field],
    paths: Paths,
    doc: Place,
    block: Option<Place>,
    selected: Selected,
    is_localized: bool,
    is_nested: bool,
}

pub(super) async fn run(req: &Req, mut args: AfterReadFields) -> Result<Document> {
    let doc = Shared::new(std::mem::take(&mut args.doc));
    let place = Place::root(&doc);
    let walk = Walk {
        req,
        id: doc.snapshot().id(),
        depth: args.depth.min(req.cms.config.max_depth),
        current_depth: args.current_depth.max(1),
        args: &args,
        populations: Mutex::default(),
    };
    let select = args.select.clone();
    walk.level(Level {
        fields: args.entity.fields(),
        paths: Paths::default(),
        doc: place.clone(),
        block: None,
        selected: Selected {
            mode: mode(select.as_deref()),
            select,
        },
        is_localized: false,
        is_nested: false,
    })
    .await?;
    let populations = std::mem::take(&mut *lock(&walk.populations));
    if !populations.is_empty() {
        let (depth, current_depth) = (walk.depth, walk.current_depth);
        Populations::new(req, &args, depth, current_depth, place)
            .run(populations)
            .await?;
    }
    Ok(doc.take())
}

fn mode(select: Option<&Select>) -> SelectMode {
    select.map_or(SelectMode::Include, Select::mode)
}

impl Selected {
    fn all() -> Self {
        Self {
            select: None,
            mode: SelectMode::Include,
        }
    }

    fn contains(&self, name: &str) -> bool {
        let Some(select) = &self.select else {
            return true;
        };
        let value = select.0.get(name);
        match self.mode {
            SelectMode::Include => is_truthy(value),
            SelectMode::Exclude => value != Some(&Value::Bool(false)),
        }
    }

    fn child(&self, name: &str) -> Self {
        let child = self.select.as_ref().and_then(|select| select.child(name));
        Self {
            select: child.map(Arc::new),
            mode: self.mode,
        }
    }

    fn rows(&self, name: &str) -> Self {
        let child = self.child(name);
        match child.select {
            Some(select) if self.mode == SelectMode::Include => {
                let mut select = Arc::unwrap_or_clone(select);
                select.0.insert("id".into(), true.into());
                Self {
                    select: Some(Arc::new(select)),
                    mode: self.mode,
                }
            }
            _ => child,
        }
    }

    fn block(&self, name: &str, block: &Block) -> Self {
        let Some(blocks) = self.child(name).select else {
            return Self {
                select: None,
                mode: self.mode,
            };
        };
        let own = blocks.0.get(&block.slug);
        let mut fields = match (self.mode, own) {
            (SelectMode::Exclude, Some(Value::Bool(false))) => Document::new(),
            (SelectMode::Include, own) if !is_truthy(own) => Document::new(),
            (SelectMode::Exclude, Some(Value::Object(fields))) => {
                return Self {
                    select: Some(Arc::new(fields.clone().into())),
                    mode: self.mode,
                };
            }
            (SelectMode::Include, Some(Value::Object(fields))) => fields.clone(),
            _ => {
                return Self {
                    select: None,
                    mode: self.mode,
                };
            }
        };
        fields.insert("id".into(), true.into());
        fields.insert("blockType".into(), true.into());
        Self {
            select: Some(Arc::new(fields.into())),
            mode: SelectMode::Include,
        }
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
        let doc = &level.doc;
        let Some(name) = field.name().filter(|_| field.affects_data()) else {
            if let FieldKind::Tabs(tabs) = &field.kind {
                for tab in tabs.tabs.iter().filter_map(Field::name) {
                    if doc.with(tab, |value| value.is_none_or(Value::is_null)) {
                        doc.set(tab, Document::new());
                    }
                }
            }
            if !field.fields().is_empty() {
                self.level(Level {
                    fields: field.fields(),
                    paths: paths.inside(field, &level.paths),
                    doc: doc.clone(),
                    block: level.block.clone(),
                    selected: level.selected.clone(),
                    is_localized: level.is_localized,
                    is_nested: level.is_nested,
                })
                .await?;
            }
            return Ok(());
        };

        let is_hidden = field.hidden && !self.args.show_hidden_fields;
        let is_removed = is_hidden && doc.has(name) && (name != "id" || level.is_nested);
        if is_removed {
            doc.remove(name);
        }
        if paths.path != "id" && !level.selected.contains(name) {
            doc.remove(name);
            return Ok(());
        }

        let is_localized = field.localized && !level.is_localized;
        let is_hoisted = is_localized && self.hoist(field, name, doc);
        if matches!(field.kind, FieldKind::Group(_)) && !doc.has(name) {
            doc.set(name, Document::new());
        }
        if matches!(field.kind, FieldKind::Point(_)) {
            let point = doc.with(name, |point| {
                let coordinates = point?.get("coordinates")?;
                (coordinates.as_array()?.len() == 2).then(|| coordinates.clone())
            });
            match point {
                Some(coordinates) => doc.set(name, coordinates),
                None => doc.remove(name),
            }
        }

        let has_locales = is_localized
            && !is_hoisted
            && self.args.locale == Some(Locale::All)
            && doc.with(name, |value| value.is_some_and(Value::is_object));
        if self.args.trigger_hooks {
            self.run_hooks(level, field, name, &paths, has_locales)
                .await?;
        }
        if let Some(Virtual::Path(path)) = &field.virtual_field
            && !is_hidden
        {
            lock(&self.populations).push(Population::path(name, path, doc));
        }

        let is_allowed = self.is_readable(level, field).await?;
        if !is_allowed {
            doc.remove(name);
        } else if !is_removed && !doc.has(name) && field.default_value.is_some() {
            let value = default_value(field, self.req).await?;
            tick().await;
            if let Some(value) = value {
                doc.set(name, value);
            }
        }

        match &field.kind {
            FieldKind::Array(_) | FieldKind::Blocks(_) => {
                self.rows(level, field, name, &paths, is_hoisted, is_hidden)
                    .await
            }
            FieldKind::Relationship(_) | FieldKind::Upload(_) | FieldKind::Join(_) => {
                lock(&self.populations).push(Population::relation(field, doc, is_localized));
                Ok(())
            }
            FieldKind::RichText(_) => {
                self.rich_text(level, field, name, &paths, has_locales)
                    .await
            }
            FieldKind::Group(_) | FieldKind::Tab(_) => {
                let group = doc.child(name);
                let groups = if is_localized && !is_hoisted {
                    let locales: Vec<_> = group.read(|locales| locales.keys().cloned().collect());
                    locales.iter().map(|locale| group.child(locale)).collect()
                } else {
                    vec![group]
                };
                join_all(groups.into_iter().map(|doc| {
                    self.level(Level {
                        fields: field.fields(),
                        paths: paths.inside(field, &level.paths),
                        doc,
                        block: level.block.clone(),
                        selected: level.selected.child(name),
                        is_localized: level.is_localized || field.localized,
                        is_nested: true,
                    })
                }))
                .await?;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn hoist(&self, field: &Field, name: &str, doc: &Place) -> bool {
        let locale = self.args.locale.as_ref();
        if !self.args.flatten_locales
            || locale == Some(&Locale::All)
            || self.req.cms.config.localization.is_none()
            || !doc.with(name, |value| {
                value.is_some_and(|value| value.is_object() || value.is_array())
            })
        {
            return false;
        }
        let value = doc.with(name, |values| {
            let own = values?.get(locale?.as_str());
            let is_missing = own.is_none_or(Value::is_null);
            let is_empty_text = own.is_some_and(|own| own == "")
                && matches!(
                    field.kind,
                    FieldKind::Slug(_) | FieldKind::Text(_) | FieldKind::Textarea(_)
                );
            if is_missing || is_empty_text {
                let codes = self.args.fallback_locale.as_ref();
                let fallback = codes
                    .iter()
                    .flat_map(|locale| locale.codes())
                    .filter_map(|code| values?.get(code))
                    .find(|value| !value.is_null() && *value != "")
                    .filter(|value| is_truthy(Some(value)));
                return fallback.or(own).cloned();
            }
            own.cloned()
        });
        match value {
            Some(value) => doc.set(name, value),
            None => doc.remove(name),
        }
        true
    }

    async fn run_hooks(
        &self,
        level: &Level<'_>,
        field: &Field,
        name: &str,
        paths: &Paths,
        has_locales: bool,
    ) -> Result<()> {
        for hook in &field.hooks.after_read {
            let args = |value| FieldHookArgs {
                value,
                operation: Some(FieldOperation::Read),
                data: Some(level.doc.snapshot()),
                sibling_data: level.doc.reference(),
                block_data: level.block.as_ref().map(Place::reference),
                original_doc: Some(level.doc.snapshot()),
                current_depth: Some(self.current_depth),
                depth: Some(self.depth),
                draft: self.args.draft,
                find_many: self.args.find_many,
                override_access: self.args.override_access,
                show_hidden_fields: self.args.show_hidden_fields,
                ..hook_args(self.req, &self.args.entity, field, level.fields, paths)
            };
            if !has_locales {
                let output = hook.call(args(level.doc.get(name))).await?;
                level.doc.apply(name, output).await;
                continue;
            }
            let values = level.doc.child(name);
            let locales: Vec<_> = values.read(|values| values.keys().cloned().collect());
            join_all(locales.iter().map(|locale| -> BoxFuture<'_, Result<()>> {
                Box::pin(async {
                    let output = hook.call(args(values.get(locale))).await?;
                    level.doc.apply_neighbours(output.data, output.sibling_data);
                    tick().await;
                    if let Some(value) = output.value {
                        values.set(locale, value);
                    }
                    Ok(())
                })
            }))
            .await?;
        }
        Ok(())
    }

    async fn is_readable(&self, level: &Level<'_>, field: &Field) -> Result<bool> {
        let rule = field.access.read.as_ref();
        let Some(rule) = rule.filter(|_| !self.args.override_access) else {
            return Ok(true);
        };
        let is_allowed = rule
            .call(FieldAccessArgs {
                id: self.id.clone(),
                data: Some(level.doc.snapshot()),
                doc: Some(level.doc.snapshot()),
                sibling_data: Some(level.doc.reference()),
                block_data: level.block.as_ref().map(Place::reference),
                ..access_args(self.req, &self.args.entity)
            })
            .await?;
        tick().await;
        Ok(is_allowed)
    }

    async fn rows(
        &self,
        level: &Level<'_>,
        field: &Field,
        name: &str,
        paths: &Paths,
        is_hoisted: bool,
        is_hidden: bool,
    ) -> Result<()> {
        let doc = &level.doc;
        let value = doc.get(name);
        let mut rows = Vec::new();
        match &value {
            Some(Value::Array(items)) if !items.is_empty() => {
                rows.extend((0..items.len()).map(|index| (index, doc.row(name, index))));
            }
            Some(Value::Array(_) | Value::Object(_)) if !is_hoisted => {
                let locales = value.as_ref().and_then(Value::as_object);
                for (locale, items) in locales.into_iter().flatten() {
                    let count = items.as_array().map_or(0, Vec::len);
                    let place = doc.child(name);
                    rows.extend((0..count).map(|index| (index, place.row(locale, index))));
                }
            }
            value => {
                let is_empty = match value {
                    Some(Value::Array(items)) => items.is_empty(),
                    value => !is_truthy(value.as_ref()),
                };
                if is_hoisted && is_empty {
                    doc.set(name, Value::Null);
                } else if !is_hidden {
                    doc.set(name, Vec::<Value>::new());
                }
            }
        }
        let is_plain = matches!(value, Some(Value::Array(_)));
        let mut levels = Vec::with_capacity(rows.len());
        for (index, row) in rows {
            let block = match &field.kind {
                FieldKind::Blocks(blocks) => {
                    let kind = row.get("blockType").unwrap_or_default();
                    let config = &self.req.cms.config;
                    let Some(block) = find_block(config, &blocks.blocks, &kind) else {
                        continue;
                    };
                    Some(block)
                }
                _ => None,
            };
            levels.push(self.level(Level {
                fields: block.map_or(field.fields(), |block| &block.fields),
                paths: paths.row(index, block.map(|block| block.slug.as_str())),
                block: block.map(|_| row.clone()).or_else(|| level.block.clone()),
                doc: row,
                selected: match block {
                    _ if !is_plain => Selected::all(),
                    Some(block) => level.selected.block(name, block),
                    None => level.selected.rows(name),
                },
                is_localized: level.is_localized || field.localized,
                is_nested: true,
            }));
        }
        join_all(levels).await?;
        Ok(())
    }

    async fn rich_text(
        &self,
        level: &Level<'_>,
        field: &Field,
        name: &str,
        paths: &Paths,
        has_locales: bool,
    ) -> Result<()> {
        let FieldKind::RichText(text) = &field.kind else {
            return Ok(());
        };
        let Some(editor) = &text.editor else {
            return Ok(());
        };
        let args = |value, locale| RichTextArgs {
            value,
            operation: Some(FieldOperation::Read),
            parent_is_localized: level.is_localized,
            data: Some(level.doc.snapshot()),
            sibling_data: level.doc.reference(),
            original_doc: Some(level.doc.snapshot()),
            current_depth: self.current_depth,
            depth: self.depth,
            draft: self.args.draft,
            find_many: self.args.find_many,
            flatten_locales: self.args.flatten_locales,
            locale,
            fallback_locale: self.args.fallback_locale.clone(),
            populate: self.args.populate.clone(),
            override_access: self.args.override_access,
            show_hidden_fields: self.args.show_hidden_fields,
            trigger_hooks: self.args.trigger_hooks,
            ..rich_text_args(self.req, &self.args.entity, field, paths)
        };
        if !has_locales {
            let args = args(level.doc.get(name), self.args.locale.clone());
            if let Some(value) = editor.after_read(args).await? {
                level.doc.set(name, value);
            }
            return Ok(());
        }
        let values = level.doc.child(name);
        let locales: Vec<_> = values.read(|values| values.keys().cloned().collect());
        join_all(locales.iter().map(|locale| -> BoxFuture<'_, Result<()>> {
            Box::pin(async {
                let args = args(values.get(locale), Some(Locale::Code(locale.clone())));
                if let Some(value) = editor.after_read(args).await? {
                    values.set(locale, value);
                }
                Ok(())
            })
        }))
        .await?;
        Ok(())
    }
}
