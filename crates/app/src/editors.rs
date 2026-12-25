use cargohold_contracts::{
    Block, BlockRef, Collection, Editor, Error, Field, FieldKind, Global, Result, SanitizedConfig,
};

fn each(fields: &mut [Field], change: &mut dyn FnMut(&mut Field) -> Result<()>) -> Result<()> {
    for field in fields {
        if !has_rich_text(std::slice::from_ref(field)) {
            continue;
        }
        if matches!(field.kind, FieldKind::RichText(_)) {
            change(field)?;
        }
        if let FieldKind::Blocks(kind) = &mut field.kind {
            for block in &mut kind.blocks {
                if let BlockRef::Block(block) = block {
                    each(&mut block.fields, change)?;
                }
            }
        }
        if let Some(fields) = field.fields_mut() {
            each(fields, change)?;
        }
    }
    Ok(())
}

fn has_rich_text(fields: &[Field]) -> bool {
    fields.iter().any(|field| match &field.kind {
        FieldKind::RichText(_) => true,
        FieldKind::Blocks(kind) => kind
            .blocks
            .iter()
            .any(|block| matches!(block, BlockRef::Block(block) if has_rich_text(&block.fields))),
        _ => has_rich_text(field.fields()),
    })
}

pub(crate) struct Entities<'a> {
    pub blocks: &'a mut [Block],
    pub collections: &'a mut [Collection],
    pub globals: &'a mut [Global],
}

impl Entities<'_> {
    fn each(&mut self, change: &mut dyn FnMut(&mut Field) -> Result<()>) -> Result<()> {
        for block in self.blocks.iter_mut() {
            each(&mut block.fields, change)?;
        }
        for collection in self.collections.iter_mut() {
            each(&mut collection.fields, change)?;
        }
        for global in self.globals.iter_mut() {
            each(&mut global.fields, change)?;
        }
        Ok(())
    }

    pub fn fill(&mut self, default: Option<&Editor>) -> Result<bool> {
        let mut is_used = false;
        self.each(&mut |field| {
            is_used = true;
            let name = field.name().map(|name| format!(" \"{name}\""));
            let FieldKind::RichText(kind) = &mut field.kind else {
                return Ok(());
            };
            if kind.editor.is_none() {
                kind.editor = default.cloned();
            }
            if kind.editor.is_some() {
                return Ok(());
            }
            Err(Error::configuration(
                "MissingEditorProp",
                format!(
                    "RichText field{} is missing the editor prop. For sub-richText fields, the editor props is required, as it would otherwise create infinite recursion.",
                    name.unwrap_or_default()
                ),
            ))
        })?;
        Ok(is_used)
    }

    pub fn prepare(&mut self, config: &SanitizedConfig) -> Result<bool> {
        let mut has_changed = false;
        self.each(&mut |field| {
            let editor = match &field.kind {
                FieldKind::RichText(kind) => kind.editor.clone(),
                _ => None,
            };
            let prepared = match editor {
                Some(editor) => editor.prepare(config, field)?,
                None => None,
            };
            if let (Some(prepared), FieldKind::RichText(kind)) = (prepared, &mut field.kind) {
                kind.editor = Some(prepared);
                has_changed = true;
            }
            Ok(())
        })?;
        Ok(has_changed)
    }
}
