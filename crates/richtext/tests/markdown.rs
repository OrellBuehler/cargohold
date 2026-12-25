use cargohold::{
    Block, BlockJsx, Cms, Collection, Config, Document, Editor, FieldKind, JsPattern, JsxEnd,
    JsxExport, JsxExportArgs, JsxImportArgs, Memory, Result, Value, array, checkbox, code,
    document, group, json as json_field, rich_text, start, text, textarea,
};
use cargohold_richtext::{
    blocks_feature, bold_feature, collect_top_level_jsx_in_lines, default_features,
    extract_frontmatter, extract_props_from_jsx_props_string, frontmatter_to_object,
    heading_feature, inline_code_feature, lexical, object_to_frontmatter, ordered_list_feature,
    props_to_jsx_string, table_feature,
};
use serde_json::{from_str, json};

fn word<'a>(fields: &'a Document, name: &str) -> &'a str {
    fields.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn picked(from: &Document, names: &[&str]) -> Document {
    let names = names.iter().map(|name| (*name, from.get(*name)));
    let filled = names.filter_map(|(name, value)| Some((name.to_string(), value?.clone())));
    filled.collect()
}

fn text_block(name: &'static str) -> BlockJsx {
    BlockJsx::new()
        .import(move |args: JsxImportArgs| -> Result<_> {
            Ok(Some(document! { name: args.children }))
        })
        .export(move |args: JsxExportArgs| -> Result<_> {
            Ok(Some(JsxExport::Tag {
                children: Some(word(&args.fields, name).into()),
                props: Document::new(),
            }))
        })
}

fn banner() -> Block {
    let jsx = BlockJsx::new()
        .import(|args: JsxImportArgs| -> Result<_> {
            let mut fields = picked(&args.props, &["type"]);
            let content = args.markdown_to_lexical.call(args.children)?;
            fields.insert("content".into(), content);
            Ok(Some(fields))
        })
        .export(|args: JsxExportArgs| -> Result<_> {
            let content = args.fields.get("content").cloned().unwrap_or_default();
            Ok(Some(JsxExport::Tag {
                children: Some(args.lexical_to_markdown.call(content)?),
                props: picked(&args.fields, &["type"]),
            }))
        });
    let inside = lexical().feature(blocks_feature().inline_block(inline_code()));
    Block::new("Banner")
        .field(text("type"))
        .field(rich_text("content").editor(inside))
        .jsx(jsx)
}

fn inline_code() -> Block {
    let jsx = text_block("code");
    Block::new("InlineCode").field(code("code")).jsx(jsx)
}

fn code_block() -> Block {
    let jsx = BlockJsx::new()
        .custom_start_regex(JsPattern::new(r"^[ \t]*```(\w+)?", ""))
        .custom_end_regex(JsxEnd::optional(r"[ \t]*```$"))
        .do_not_trim_children(true)
        .import(|args: JsxImportArgs| -> Result<_> {
            let language = args.open_match.groups[1].clone();
            let code = args.children.strip_prefix('\n').unwrap_or(&args.children);
            let code = code.strip_suffix('\n').unwrap_or(code);
            let shown = language.as_deref().unwrap_or("undefined");
            let is_single = args.close_match.is_some()
                && !code.contains('\n')
                && args.open_match.input.trim() != format!("```{shown}");
            if is_single {
                return Ok(Some(
                    document! { "language": "", "code": format!("{shown}{code}") },
                ));
            }
            let mut fields = document! { "code": code };
            if let Some(language) = language {
                fields.insert("language".into(), language.into());
            }
            Ok(Some(fields))
        })
        .export(|args: JsxExportArgs| -> Result<_> {
            let (language, code) = (word(&args.fields, "language"), word(&args.fields, "code"));
            let text = if !code.contains('\n') && language.is_empty() {
                format!("```{code}```")
            } else if code.is_empty() {
                format!("```{language}\n```")
            } else {
                format!("```{language}\n{code}\n```")
            };
            Ok(Some(JsxExport::Text(text)))
        });
    Block::new("Code")
        .field(text("language"))
        .field(code("code"))
        .jsx(jsx)
}

fn install_options() -> Block {
    const NAMES: [&str; 6] = [
        "global",
        "packageId",
        "someNestedObject",
        "uniqueId",
        "update",
        "someObject",
    ];
    let jsx = BlockJsx::new()
        .import(|args: JsxImportArgs| -> Result<_> { Ok(Some(picked(&args.props, &NAMES))) })
        .export(|args: JsxExportArgs| -> Result<_> {
            Ok(Some(JsxExport::Tag {
                children: None,
                props: picked(&args.fields, &NAMES),
            }))
        });
    Block::new("PackageInstallOptions")
        .field(textarea("packageId"))
        .field(checkbox("global"))
        .field(json_field("someObject"))
        .field(checkbox("update"))
        .field(text("uniqueId"))
        .field(code("someNestedObject"))
        .jsx(jsx)
}

fn rest_examples() -> Block {
    let jsx = BlockJsx::new()
        .import(|args: JsxImportArgs| -> Result<_> { Ok(Some(picked(&args.props, &["data"]))) })
        .export(|args: JsxExportArgs| -> Result<_> {
            Ok(Some(JsxExport::Tag {
                children: None,
                props: picked(&args.fields, &["data"]),
            }))
        });
    let example = group("example")
        .field(text("slug"))
        .field(json_field("req"))
        .field(json_field("res"))
        .field(textarea("drawerContent"));
    let data = array("data")
        .field(text("operation"))
        .field(text("method"))
        .field(text("path"))
        .field(text("description"))
        .field(example);
    Block::new("restExamples").field(data).jsx(jsx)
}

async fn cms() -> Cms {
    let blocks = blocks_feature()
        .block(banner())
        .block(code_block())
        .block(install_options())
        .block(
            Block::new("TextContainerNoTrim")
                .field(text("text"))
                .jsx(text_block("text").do_not_trim_children(true)),
        )
        .block(
            Block::new("TextContainer")
                .field(text("text"))
                .jsx(text_block("text")),
        )
        .block(rest_examples())
        .inline_block(inline_code());
    let mut features = default_features();
    features.extend([table_feature(), blocks.into()]);
    let small = [
        bold_feature(),
        inline_code_feature(),
        heading_feature().enabled_heading_sizes(["h4", "h2"]).into(),
        ordered_list_feature(),
    ];
    let posts = Collection::new("posts")
        .field(rich_text("rich").editor(lexical().features(features)))
        .field(rich_text("small").editor(lexical().features(small)));
    start(Config::new("secret", Memory).collection(posts))
        .await
        .unwrap()
}

fn editor(cms: &Cms, name: &str) -> Editor {
    let posts = cms.collection("posts").unwrap();
    let field = posts.fields.iter().find(|field| field.name() == Some(name));
    let FieldKind::RichText(kind) = &field.unwrap().kind else {
        panic!("{name} is no rich text");
    };
    kind.editor.clone().unwrap()
}

fn without_ids(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            let is_new = |id: &Value| {
                let id = id.as_str().unwrap_or_default();
                id.len() == 24 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
            };
            if fields.get("id").is_some_and(is_new) {
                fields.shift_remove("id");
            }
            fields.values_mut().for_each(without_ids);
        }
        Value::Array(items) => items.iter_mut().for_each(without_ids),
        _ => {}
    }
}

fn report(wrong: &[String], all: usize) {
    let shown = wrong.iter().take(12).cloned().collect::<Vec<_>>();
    assert!(
        wrong.is_empty(),
        "{} of {all} differ\n{}",
        wrong.len(),
        shown.join("\n\n")
    );
}

#[test]
fn markdown_is_read_and_written_like_in_payload() {
    let cms = tokio::runtime::Runtime::new().unwrap().block_on(cms());
    let editors = [editor(&cms, "rich"), editor(&cms, "small")];
    let mut wrong = Vec::new();
    let lines: Vec<_> = include_str!("payload/markdown.jsonl").lines().collect();
    for line in &lines {
        let case: Value = from_str(line).unwrap();
        let editor = &editors[usize::try_from(case["editor"].as_u64().unwrap()).unwrap()].0;
        let markdown = case["markdown"].as_str().unwrap();
        let state = editor.read_markdown(markdown);
        let mut own = state.as_ref().cloned().unwrap_or_default();
        without_ids(&mut own);
        let back = state.is_ok().then(|| editor.write_markdown(&own));
        if own != case["state"] {
            wrong.push(format!(
                "{markdown}\n  payload: {}\n  own:     {own} {:?}",
                case["state"],
                state.err()
            ));
            continue;
        }
        let own = back.map(|back| back.unwrap_or_else(|error| error.to_string()));
        if json!(own) != case["back"] {
            wrong.push(format!(
                "{markdown}\n  payload back: {}\n  own back:     {}",
                case["back"],
                json!(own)
            ));
        }
    }
    report(&wrong, lines.len());
}

#[test]
fn rich_text_is_written_as_markdown_like_in_payload() {
    let cms = tokio::runtime::Runtime::new().unwrap().block_on(cms());
    let editor = editor(&cms, "rich").0;
    let mut wrong = Vec::new();
    let lines: Vec<_> = include_str!("payload/to_markdown.jsonl").lines().collect();
    for line in &lines {
        let case: Value = from_str(line).unwrap();
        let own = editor.write_markdown(&case["state"]);
        let own = json!(own.unwrap_or_else(|error| error.to_string()));
        if own != case["markdown"] {
            wrong.push(format!(
                "{}\n  payload: {}\n  own:     {own}",
                case["state"], case["markdown"]
            ));
        }
    }
    report(&wrong, lines.len());
}

fn helper(case: &[Value]) -> Value {
    let input = &case[1];
    let text = input.as_str().unwrap_or_default();
    match case[0].as_str().unwrap() {
        "props" => match extract_props_from_jsx_props_string(text) {
            Ok(props) => {
                let back = props_to_jsx_string(&props);
                json!(["props", input, props, back])
            }
            Err(_) => json!(["props", input, null, null]),
        },
        "values" => json!([
            "values",
            input,
            props_to_jsx_string(input.as_object().unwrap())
        ]),
        "frontmatter" => {
            let parts = extract_frontmatter(text);
            let object = frontmatter_to_object(&parts.frontmatter);
            let back = object_to_frontmatter(&object);
            let parts = json!({ "content": parts.content, "frontmatter": parts.frontmatter });
            json!(["frontmatter", input, parts, object, back])
        }
        _ => {
            let markdown = case[2].as_str().unwrap();
            let lines: Vec<_> = markdown.split('\n').map(String::from).collect();
            let tags = collect_top_level_jsx_in_lines(&lines, text).ok();
            let tags = tags.map(|tags| {
                let tags = tags.into_iter();
                tags.map(|tag| json!({ "content": tag.content, "propsString": tag.props_string }))
                    .collect::<Vec<_>>()
            });
            json!(["tags", input, markdown, tags])
        }
    }
}

#[test]
fn jsx_and_frontmatter_are_read_and_written_like_in_payload() {
    let lines = include_str!("payload/jsx.jsonl").lines();
    let mut wrong = Vec::new();
    let mut all = 0;
    for line in lines {
        all += 1;
        let case: Value = from_str(line).unwrap();
        let own = helper(case.as_array().unwrap());
        if own != case {
            wrong.push(format!("payload: {case}\nown:     {own}"));
        }
    }
    report(&wrong, all);
}

#[test]
fn deep_nesting_is_limited() {
    let cms = tokio::runtime::Runtime::new().unwrap().block_on(cms());
    let editor = editor(&cms, "rich").0;
    let list: String = (0..200)
        .map(|depth| format!("{}- a\n", "    ".repeat(depth)))
        .collect();
    let state = editor.read_markdown(&list).unwrap();
    assert_eq!(editor.write_markdown(&state).unwrap().lines().count(), 200);
    let banners = format!("{}{}", "<Banner>\n".repeat(400), "</Banner>\n".repeat(400));
    assert!(editor.read_markdown(&banners).is_err());
    let value = format!(
        "<Banner a={{{}{}}} />",
        "[".repeat(100_000),
        "]".repeat(100_000)
    );
    assert!(editor.read_markdown(&value).is_err());
}
