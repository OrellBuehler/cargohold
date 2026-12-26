use std::io::Read;

use cargohold::{
    Config, Error, FieldKind, Result, Value, json,
    richtext::{extract_frontmatter, frontmatter_to_object},
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Input {
    mdx: Option<String>,
    state: Option<Value>,
}

pub fn convert_markdown(config: Config) -> Result<Value> {
    let mut data = String::new();
    std::io::stdin().read_to_string(&mut data)?;
    let input: Input = serde_json::from_str(&data)?;
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let (config, _) = runtime.block_on(cargohold::sanitize(config))?;
    let mut fields = config.collections.iter().flat_map(|config| &*config.fields);
    let editor = fields
        .find_map(|field| match &field.kind {
            FieldKind::RichText(kind) => kind.editor.clone(),
            _ => None,
        })
        .ok_or_else(|| Error::internal("The app has no rich text field"))?;
    let Some(mdx) = input.mdx else {
        let state = input.state.unwrap_or_default();
        return Ok(editor.0.write_markdown(&state)?.into());
    };
    let parts = extract_frontmatter(&mdx);
    let front_matter: Value = frontmatter_to_object(&parts.frontmatter)
        .into_iter()
        .map(|(key, value)| json!({ "key": key, "value": value }))
        .collect();
    let state = editor.0.read_markdown(&parts.content)?;
    Ok(json!({ "editorState": state, "frontMatter": front_matter }))
}
