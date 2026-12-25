use cargohold_contracts::{
    BeforeDuplicateFields, BoxFuture, Document, Field, FieldHookArgs, FieldKind, Req, Result, Value,
};
use cargohold_fields::js::is_truthy;

use super::{
    hook_args,
    paths::Paths,
    state::{Place, Shared, rows},
    values::find_block,
};
use crate::join::{join_all, tick};

struct Walk<'a> {
    req: &'a Req,
    args: &'a BeforeDuplicateFields,
}

struct Level<'a> {
    fields: &'a [Field],
    paths: Paths,
    doc: Place,
    block: Option<Place>,
    is_localized: bool,
}

pub(super) async fn run(req: &Req, mut args: BeforeDuplicateFields) -> Result<Document> {
    let doc = Shared::new(std::mem::take(&mut args.doc));
    let walk = Walk { req, args: &args };
    walk.level(Level {
        fields: args.entity.fields(),
        paths: Paths::default(),
        doc: Place::root(&doc),
        block: None,
        is_localized: false,
    })
    .await?;
    Ok(doc.take())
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
            if !field.fields().is_empty() {
                self.level(Level {
                    fields: field.fields(),
                    paths: paths.inside(field, &level.paths),
                    doc: doc.clone(),
                    block: level.block.clone(),
                    is_localized: level.is_localized,
                })
                .await?;
            }
            return Ok(());
        };
        if field.disable_duplicate {
            doc.remove(name);
            return Ok(());
        }

        let localization = self.req.cms.config.localization.as_ref();
        let localization = localization.filter(|_| field.localized && !level.is_localized);
        let Some(localization) = localization else {
            if !field.hooks.before_duplicate.is_empty()
                && let Some(value) = self.run_hooks(level, field, &paths, doc.get(name)).await?
            {
                doc.set(name, value);
            }
            return self.nested(level, field, &paths, doc, name).await;
        };

        let locales = localization.locales.iter().map(|locale| &locale.code);
        if !field.hooks.before_duplicate.is_empty() {
            let mut values = Document::new();
            for locale in locales.clone() {
                let value = doc.with(name, |values| values?.get(locale).cloned());
                if let Some(value) = self.run_hooks(level, field, &paths, value).await? {
                    values.insert(locale.clone(), value);
                }
            }
            doc.set(name, values);
        }
        doc.fill_object(name);
        let values = doc.child(name);
        let locales = locales.filter(|locale| values.with(locale, is_truthy));
        join_all(locales.map(|locale| -> BoxFuture<'_, Result<()>> {
            let values = &values;
            let paths = &paths;
            Box::pin(async move { self.nested(level, field, paths, values, locale).await })
        }))
        .await?;
        Ok(())
    }

    async fn nested(
        &self,
        level: &Level<'_>,
        field: &Field,
        paths: &Paths,
        doc: &Place,
        name: &str,
    ) -> Result<()> {
        let is_localized = level.is_localized || field.localized;
        let levels = match &field.kind {
            FieldKind::Array(_) => (0..rows(doc, name, |_| ()).len())
                .map(|index| Level {
                    fields: field.fields(),
                    paths: paths.row(index, None),
                    doc: doc.row(name, index),
                    block: level.block.clone(),
                    is_localized,
                })
                .collect(),
            FieldKind::Blocks(blocks) => {
                let config = &self.req.cms.config;
                let kinds = rows(doc, name, |row| row.get("blockType").cloned());
                let blocks = kinds.into_iter().enumerate().filter_map(|(index, kind)| {
                    let block = find_block(config, &blocks.blocks, &kind?)?;
                    let row = doc.row(name, index);
                    Some(Level {
                        fields: &block.fields,
                        paths: paths.row(index, Some(&block.slug)),
                        block: Some(row.clone()),
                        doc: row,
                        is_localized,
                    })
                });
                blocks.collect()
            }
            FieldKind::Group(_) | FieldKind::Tab(_) => {
                doc.fill_object(name);
                vec![Level {
                    fields: field.fields(),
                    paths: paths.inside(field, &level.paths),
                    doc: doc.child(name),
                    block: level.block.clone(),
                    is_localized,
                }]
            }
            _ => Vec::new(),
        };
        join_all(levels.into_iter().map(|level| self.level(level))).await?;
        Ok(())
    }

    async fn run_hooks(
        &self,
        level: &Level<'_>,
        field: &Field,
        paths: &Paths,
        value: Option<Value>,
    ) -> Result<Option<Value>> {
        let mut result = None;
        for hook in &field.hooks.before_duplicate {
            let doc = level.doc.reference();
            let output = hook
                .call(FieldHookArgs {
                    value: value.clone(),
                    data: Some(level.doc.snapshot()),
                    sibling_data: doc.clone(),
                    block_data: level.block.as_ref().map(Place::reference),
                    sibling_doc_with_locales: Some(doc.clone()),
                    previous_sibling_doc: Some(doc),
                    previous_value: value.clone(),
                    override_access: self.args.override_access,
                    ..hook_args(self.req, &self.args.entity, field, level.fields, paths)
                })
                .await?;
            level.doc.apply_neighbours(output.data, output.sibling_data);
            tick().await;
            result = output.value;
        }
        Ok(result)
    }
}
