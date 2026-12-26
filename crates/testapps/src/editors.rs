use cargohold::{BlockRef, Document, Editor, Field, FieldKind, SanitizedConfig, Value, json};

const DEEPEST: usize = 3;

pub fn describe_editors(config: &SanitizedConfig) -> Document {
    let mut walk = Walk {
        config,
        editors: Document::new(),
    };
    if let Some(editor) = &config.editor {
        walk.editor(editor, "editor", 0);
    }
    for block in &config.blocks {
        walk.fields(&block.fields, &format!("blocks.{}", block.slug), 0);
    }
    for collection in &config.collections {
        let path = format!("collections.{}", collection.slug);
        walk.fields(&collection.fields, &path, 0);
    }
    for global in &config.globals {
        walk.fields(&global.fields, &format!("globals.{}", global.slug), 0);
    }
    walk.editors
}

struct Walk<'a> {
    config: &'a SanitizedConfig,
    editors: Document,
}

impl Walk<'_> {
    fn fields(&mut self, fields: &[Field], path: &str, depth: usize) {
        for field in fields {
            let path = match field.name() {
                Some(name) => format!("{path}.{name}"),
                None => path.into(),
            };
            match &field.kind {
                FieldKind::RichText(kind) => {
                    if let Some(editor) = &kind.editor {
                        self.editor(editor, &path, depth);
                    }
                }
                FieldKind::Blocks(kind) => {
                    for block in &kind.blocks {
                        if let BlockRef::Block(block) = block {
                            self.fields(&block.fields, &format!("{path}.{}", block.slug), depth);
                        }
                    }
                }
                _ => self.fields(field.fields(), &path, depth),
            }
        }
    }

    fn editor(&mut self, editor: &Editor, path: &str, depth: usize) {
        let Some(panel) = editor.panel().filter(|_| depth < DEEPEST) else {
            return;
        };
        let features = panel.features.iter().map(|feature| {
            json!({
                "slug": feature.key,
                "client": feature.client,
                "props": feature.client_props,
                "imports": feature.imports,
            })
        });
        let all = editor.sub_fields(self.config);
        let is_own = |name: &str| !name.starts_with("blocks.") || name.ends_with(".fields");
        let own = all.iter().filter(|(name, _)| is_own(name));
        let fields: Document = own
            .clone()
            .map(|(name, own)| (name.clone(), json!(own)))
            .collect();
        let admin = &panel.admin;
        let description = json!({
            "admin": {
                "hideAddBlockButton": admin.hide_add_block_button,
                "hideDraggableBlockElement": admin.hide_draggable_block_element,
                "hideGutter": admin.hide_gutter,
                "hideInsertParagraphAtEnd": admin.hide_insert_paragraph_at_end,
                "placeholder": admin.placeholder,
            },
            "config": panel.config,
            "features": features.collect::<Value>(),
            "fields": fields,
            "views": panel.views,
        });
        self.editors.insert(path.into(), description);
        for (name, fields) in own {
            self.fields(fields, &format!("{path}.{name}"), depth + 1);
        }
    }
}
