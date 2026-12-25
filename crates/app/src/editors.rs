use std::cell::RefCell;

use cargohold_contracts::{
    Block, BlockRef, Collection, Document, Editor, Error, Field, FieldKind, Global, PrepareEditor,
    Result, SanitizedConfig,
};

use indexmap::IndexMap;

use crate::{
    fields::{FieldSanitizer, Place, Shared},
    settings::merge,
};

pub(crate) fn has_rich_text(fields: &[Field]) -> bool {
    fields.iter().any(|field| match &field.kind {
        FieldKind::RichText(_) => true,
        FieldKind::Blocks(kind) => kind
            .blocks
            .iter()
            .any(|block| matches!(block, BlockRef::Block(block) if has_rich_text(&block.fields))),
        _ => has_rich_text(field.fields()),
    })
}

pub(crate) struct Editors<'a> {
    pub config: &'a SanitizedConfig,
    pub default: Option<&'a Editor>,
    pub shared: &'a Shared,
    pub translations: &'a RefCell<IndexMap<String, Document>>,
}

impl Editors<'_> {
    pub fn finish(
        &self,
        blocks: &mut [Block],
        collections: &mut [Collection],
        globals: &mut [Global],
    ) -> Result<()> {
        for block in blocks {
            self.fields(&mut block.fields, false)?;
        }
        for collection in collections {
            self.fields(&mut collection.fields, false)?;
        }
        for global in globals {
            self.fields(&mut global.fields, false)?;
        }
        Ok(())
    }

    pub fn prepare(&self, editor: &Editor, is_root: bool, is_localized: bool) -> Result<Editor> {
        let finish_fields = |mut fields: Vec<Field>| {
            let sanitizer = FieldSanitizer {
                shared: self.shared,
                reserved: &[],
            };
            let place = Place {
                is_localized,
                ..Place::default()
            };
            sanitizer.all(&mut fields, &place)?;
            let below = Editors {
                default: self.default.filter(|_| !is_root),
                ..*self
            };
            below.fields(&mut fields, is_localized)?;
            Ok(fields)
        };
        let prepared = editor.prepare(PrepareEditor {
            config: self.config,
            is_root,
            parent_is_localized: is_localized,
            finish_fields: &finish_fields,
        })?;
        let prepared = prepared.unwrap_or_else(|| editor.clone());
        let mut translations = self.translations.borrow_mut();
        for language in self.config.i18n.supported_languages.keys() {
            let own = prepared.translations(language);
            if !own.is_empty() {
                merge(translations.entry(language.clone()).or_default(), &own);
            }
        }
        Ok(prepared)
    }

    fn fields(&self, fields: &mut [Field], is_localized: bool) -> Result<()> {
        for field in fields {
            if !has_rich_text(std::slice::from_ref(field)) {
                continue;
            }
            let is_localized = is_localized || field.localized;
            if let FieldKind::RichText(kind) = &field.kind {
                let editor = match &kind.editor {
                    Some(editor) => self.prepare(editor, false, is_localized)?,
                    None => self.default.cloned().ok_or_else(|| missing_editor(field))?,
                };
                if let FieldKind::RichText(kind) = &mut field.kind {
                    kind.editor = Some(editor);
                }
                continue;
            }
            if let FieldKind::Blocks(kind) = &mut field.kind {
                for block in &mut kind.blocks {
                    if let BlockRef::Block(block) = block {
                        self.fields(&mut block.fields, is_localized)?;
                    }
                }
            }
            if let Some(fields) = field.fields_mut() {
                self.fields(fields, is_localized)?;
            }
        }
        Ok(())
    }
}

fn missing_editor(field: &Field) -> Error {
    let name = field.name().map(|name| format!(" \"{name}\""));
    Error::configuration(
        "MissingEditorProp",
        format!(
            "RichText field{} is missing the editor prop. For sub-richText fields, the editor props is required, as it would otherwise create infinite recursion.",
            name.unwrap_or_default()
        ),
    )
}
