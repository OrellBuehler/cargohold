use cargohold_contracts::{
    BlockJsx, Document, JsPattern, JsxEnd, JsxExport, JsxExportArgs, JsxImportArgs, Result, Value,
    document,
};

pub fn code_converter() -> BlockJsx {
    BlockJsx::new()
        .custom_start_regex(JsPattern::new(r"^[ \t]*```(\w+)?", ""))
        .custom_end_regex(JsxEnd::optional(r"[ \t]*```$"))
        .do_not_trim_children(true)
        .import(import)
        .export(export)
}

fn import(args: JsxImportArgs) -> Result<Option<Document>> {
    let language = args.open_match.groups.get(1).cloned().flatten();
    let code = args.children.strip_prefix('\n').unwrap_or(&args.children);
    let code = code.strip_suffix('\n').unwrap_or(code);
    let shown = language.as_deref().unwrap_or("undefined");
    let is_single = args.close_match.is_some()
        && !code.contains('\n')
        && args.open_match.input.trim() != format!("```{shown}");
    if is_single {
        return Ok(Some(
            document! { "code": format!("{shown}{code}"), "language": "" },
        ));
    }
    let mut fields = document! { "code": code };
    if let Some(language) = language {
        fields.insert("language".into(), language.into());
    }
    Ok(Some(fields))
}

fn export(args: JsxExportArgs) -> Result<Option<JsxExport>> {
    let word = |name: &str| args.fields.get(name).and_then(Value::as_str).unwrap_or("");
    let (language, code) = (word("language"), word("code"));
    let text = if !code.contains('\n') && language.is_empty() {
        format!("```{code}```")
    } else if code.is_empty() {
        format!("```{language}\n```")
    } else {
        format!("```{language}\n{code}\n```")
    };
    Ok(Some(JsxExport::Text(text)))
}
