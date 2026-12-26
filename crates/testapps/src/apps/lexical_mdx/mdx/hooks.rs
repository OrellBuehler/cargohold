use std::{env, fs, path::PathBuf};

use cargohold::{
    BeforeChangeArgs, Document, Editor, Error, FieldKind, ReadHookArgs, Result,
    SanitizedCollection, Value,
    js::{Js, log},
    json,
    richtext::{extract_frontmatter, frontmatter_to_object, object_to_frontmatter},
};

fn docs_folder() -> Result<PathBuf> {
    Ok(env::current_dir()?.join("sampleDocs"))
}

fn doc_file(doc: &Document) -> Result<PathBuf> {
    Ok(docs_folder()?.join(
        doc.get("docPath")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    ))
}

pub fn rich_text_editor(collection: &SanitizedCollection) -> Result<Editor> {
    let mut fields = collection.fields.iter();
    let field = fields.find(|field| field.name() == Some("richText"));
    match field.map(|field| &field.kind) {
        Some(FieldKind::RichText(kind)) => kind.editor.clone(),
        _ => None,
    }
    .ok_or_else(|| Error::internal("The collection has no field richText"))
}

pub fn editor_json_to_mdx(
    editor: &Editor,
    state: &Value,
    front_matter: Option<&Value>,
) -> Result<String> {
    let mut state = state.clone();
    let markdown = loop {
        match editor.0.write_markdown(&state) {
            Ok(markdown) => break markdown,
            Err(error) => log::error(format!("Error parsing editor state {error}")),
        }
        let children = state.pointer_mut("/root/children");
        if children
            .and_then(Value::as_array_mut)
            .and_then(Vec::pop)
            .is_none()
        {
            break String::new();
        }
    };
    let entries = front_matter.and_then(Value::as_array).into_iter().flatten();
    let front_matter = entries
        .map(|entry| {
            let value = |name: &str| entry.get(name).cloned().unwrap_or("undefined".into());
            (value("key").to_text(), value("value"))
        })
        .collect();
    let front_matter = object_to_frontmatter(&front_matter).filter(|text| !text.is_empty());
    Ok(match front_matter {
        Some(front_matter) => format!("{front_matter}\n{markdown}"),
        None => markdown,
    })
}

pub fn mdx_to_editor_json(editor: &Editor, mdx: &str) -> Result<(Value, Value)> {
    let parts = extract_frontmatter(mdx);
    let state = editor.0.read_markdown(&parts.content)?;
    let entries = frontmatter_to_object(&parts.frontmatter).into_iter();
    let entries = entries.map(|(key, value)| json!({ "key": key, "value": value }));
    Ok((state, entries.collect()))
}

pub fn save_mdx_before_change(args: BeforeChangeArgs) -> Result<Option<Document>> {
    if args.req.context.get("seed").is_truthy() {
        return Ok(Some(args.data));
    }
    let editor = rich_text_editor(&args.collection)?;
    let value = args.data.get("richText").cloned().unwrap_or_default();
    let markdown = editor_json_to_mdx(&editor, &value, args.data.get("frontMatter"))?;
    if !markdown.trim().is_empty() {
        fs::create_dir_all(docs_folder()?)?;
        fs::write(doc_file(&args.data)?, markdown)?;
    }
    Ok(None)
}

pub fn load_mdx_after_read(args: ReadHookArgs) -> Result<Option<Document>> {
    let mut doc = args.doc;
    if args.req.context.get("seed").is_truthy() {
        return Ok(Some(doc));
    }
    let editor = rich_text_editor(&args.collection)?;
    let mdx = fs::read_to_string(doc_file(&doc)?)?;
    let (state, front_matter) = mdx_to_editor_json(&editor, &mdx)?;
    doc.insert("richText".into(), state);
    doc.insert("frontMatter".into(), front_matter);
    Ok(Some(doc))
}
