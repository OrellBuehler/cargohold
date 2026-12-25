use cargohold_contracts::{
    AfterChangeFields, BoxFuture, Document, DocumentExt, DocumentRef, Field, FieldHookArgs,
    FieldKind, Req, Result, RichTextArgs, Value,
};

use super::{
    hook_args,
    paths::Paths,
    rich_text_args,
    state::{Place, Shared, child_ref, row_ref},
    values::find_block,
};
use crate::join::{join_all, tick};

struct Walk<'a> {
    req: &'a Req,
    args: &'a AfterChangeFields,
    doc: Shared,
}

struct Level<'a> {
    fields: &'a [Field],
    paths: Paths,
    doc: Node,
    data: DocumentRef,
    previous: DocumentRef,
    block: Option<DocumentRef>,
    is_localized: bool,
}

#[derive(Clone)]
struct Node {
    base: Place,
    layers: Vec<Shared>,
}

impl Node {
    fn new(base: Place) -> Self {
        Self {
            base,
            layers: Vec::new(),
        }
    }

    fn copy(mut self) -> Self {
        self.layers.push(Shared::new(Document::new()));
        self
    }

    fn place(&self, name: &str) -> Place {
        let mut layers = self.layers.iter().rev().map(Place::root);
        layers
            .find(|layer| layer.has(name))
            .unwrap_or_else(|| self.base.clone())
    }

    fn get(&self, name: &str) -> Option<Value> {
        self.place(name).get(name)
    }

    fn set(&self, name: &str, value: Value) {
        let place = self.layers.last().map(Place::root);
        place.as_ref().unwrap_or(&self.base).set(name, value);
    }
}

pub(super) async fn run(req: &Req, mut args: AfterChangeFields) -> Result<Document> {
    let doc = Shared::new(std::mem::take(&mut args.doc));
    let walk = Walk {
        req,
        args: &args,
        doc: doc.clone(),
    };
    walk.level(Level {
        fields: args.entity.fields(),
        paths: Paths::default(),
        doc: Node::new(Place::root(&doc)),
        data: DocumentRef::new(args.data.clone()),
        previous: walk.previous(),
        block: None,
        is_localized: false,
    })
    .await?;
    drop(walk);
    Ok(doc.take())
}

fn at_path(name: &str, path: &str, get: impl Fn(&str) -> Option<Value>) -> Option<Value> {
    let nested = match path.split_once('.') {
        Some((first, rest)) => match get(first) {
            Some(Value::Object(document)) => document.at(rest).cloned(),
            _ => None,
        },
        None => get(path),
    };
    nested
        .filter(|value| !value.is_null())
        .or_else(|| get(name))
}

impl Walk<'_> {
    fn previous(&self) -> DocumentRef {
        DocumentRef::new(self.args.previous_doc.clone())
    }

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
        let previous = if level.previous.is_empty() {
            self.previous()
        } else {
            level.previous.clone()
        };
        let is_localized = level.is_localized || field.localized;
        let Some(name) = field.name().filter(|_| field.affects_data()) else {
            if field.fields().is_empty() {
                return Ok(());
            }
            let is_tab = matches!(field.kind, FieldKind::Tab(_));
            return self
                .level(Level {
                    fields: field.fields(),
                    paths: paths.inside(field, &level.paths),
                    doc: if is_tab {
                        level.doc.clone()
                    } else {
                        level.doc.clone().copy()
                    },
                    data: level.data.clone(),
                    previous: if is_tab {
                        self.previous()
                    } else {
                        level.previous.clone()
                    },
                    block: level.block.clone(),
                    is_localized,
                })
                .await;
        };

        let previous_value = at_path(name, &paths.path, |name| previous.get(name).cloned());
        for hook in &field.hooks.after_change {
            let output = hook
                .call(FieldHookArgs {
                    value: at_path(name, &paths.path, |name| level.doc.get(name)),
                    operation: Some(self.args.operation),
                    data: Some(self.args.data.clone()),
                    sibling_data: level.data.clone(),
                    block_data: level.block.clone(),
                    original_doc: Some(self.doc.snapshot()),
                    previous_doc: Some(self.args.previous_doc.clone()),
                    previous_value: previous_value.clone(),
                    previous_sibling_doc: Some(level.previous.clone()),
                    draft: self.args.draft,
                    ..hook_args(self.req, &self.args.entity, field, level.fields, &paths)
                })
                .await?;
            Place::root(&self.doc).apply_neighbours(output.data, Vec::new());
            tick().await;
            if let Some(value) = output.value {
                level.doc.set(name, value);
            }
        }

        match &field.kind {
            FieldKind::Array(array) => {
                let place = level.doc.place(name);
                join_all((0..count(&place, name)).map(|index| {
                    self.level(Level {
                        fields: &array.fields,
                        paths: paths.row(index, None),
                        doc: Node::new(place.row(name, index)).copy(),
                        data: row_ref(&level.data, name, index),
                        previous: row_ref(&self.previous(), name, index),
                        block: level.block.clone(),
                        is_localized,
                    })
                }))
                .await?;
            }
            FieldKind::Blocks(blocks) => {
                let place = level.doc.place(name);
                let mut levels = Vec::new();
                for index in 0..count(&place, name) {
                    let row = place.row(name, index);
                    let kind = row.get("blockType").unwrap_or_default();
                    let config = &self.req.cms.config;
                    let Some(block) = find_block(config, &blocks.blocks, &kind) else {
                        continue;
                    };
                    let data = row_ref(&level.data, name, index);
                    levels.push(self.level(Level {
                        fields: &block.fields,
                        paths: paths.row(index, Some(&block.slug)),
                        doc: Node::new(row).copy(),
                        block: Some(data.clone()),
                        data,
                        previous: row_ref(&previous, name, index),
                        is_localized,
                    }));
                }
                join_all(levels).await?;
            }
            FieldKind::RichText(text) => {
                let Some(editor) = &text.editor else {
                    return Ok(());
                };
                let args = RichTextArgs {
                    value: level.doc.get(name),
                    operation: Some(self.args.operation),
                    parent_is_localized: level.is_localized,
                    data: Some(self.args.data.clone()),
                    sibling_data: level.data.clone(),
                    original_doc: Some(self.doc.snapshot()),
                    previous_value,
                    draft: self.args.draft,
                    ..rich_text_args(self.req, &self.args.entity, field, &paths)
                };
                if let Some(value) = editor.after_change(args).await? {
                    level.doc.set(name, value);
                }
            }
            FieldKind::Group(_) | FieldKind::Tab(_) => {
                let previous = match &field.kind {
                    FieldKind::Tab(_) => &level.previous,
                    _ => &self.previous(),
                };
                self.level(Level {
                    fields: field.fields(),
                    paths: paths.inside(field, &level.paths),
                    doc: Node::new(level.doc.place(name).child(name)),
                    data: child_ref(&level.data, name),
                    previous: child_ref(previous, name),
                    block: level.block.clone(),
                    is_localized,
                })
                .await?;
            }
            _ => {}
        }
        Ok(())
    }
}

fn count(place: &Place, name: &str) -> usize {
    place.with(name, |rows| {
        rows.and_then(Value::as_array).map_or(0, Vec::len)
    })
}
