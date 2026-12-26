use cargohold::{
    Block, Collection, CollectionAdmin, Error, Field, Result, Value, array, blocks, collapsible,
    group,
    js::Js,
    number,
    plugins::import_export::{FieldTransformArgs, ImportExportField},
    row, tab, tabs, text,
};

pub fn in_lower_case(args: FieldTransformArgs) -> Value {
    match args.value {
        Value::String(text) => text.to_lowercase().into(),
        value => value.clone(),
    }
}

fn with_suffix(args: &FieldTransformArgs, suffix: &str) -> Value {
    match args.value {
        Value::String(text) => format!("{text}{suffix}").into(),
        value => value.clone(),
    }
}

fn crash_or_add(args: &FieldTransformArgs, hook: &str, suffix: &str) -> Result<Value> {
    if args.value == "CRASH" {
        let message = format!("Field-level {hook} hook intentionally crashed");
        return Err(Error::internal(message));
    }
    Ok(with_suffix(args, suffix))
}

fn email_field_with_hooks() -> Field {
    text("email")
        .before_export(in_lower_case)
        .before_import(in_lower_case)
        .into()
}

pub fn posts_with_field_hooks() -> Collection {
    Collection::new("posts-with-field-hooks")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(text("secret"))
        .field(number("count"))
        .field(
            text("customExport")
                .before_export(|args: FieldTransformArgs| {
                    let format = args.format.as_str();
                    args.sibling_data
                        .insert(format!("{}_format", args.column_name), format.into());
                    format!("{} exported", args.value.to_text())
                })
                .default_value("raw value"),
        )
        .field(
            text("customImport").before_import(|args: FieldTransformArgs| {
                with_suffix(&args, &format!("_imported_{}", args.format.as_str()))
            }),
        )
        .field(email_field_with_hooks())
        .field(
            group("group").field(
                tabs().tab(
                    tab("namedTab").field(
                        text("deepField")
                            .before_export(|args: FieldTransformArgs| {
                                format!("{} deep_exported", args.value.to_text())
                            })
                            .default_value("deep value"),
                    ),
                ),
            ),
        )
        .field(
            array("items").field(
                text("note")
                    .before_export(|args: FieldTransformArgs| with_suffix(&args, " array_exported"))
                    .before_import(|args: FieldTransformArgs| {
                        with_suffix(&args, "_array_imported")
                    }),
            ),
        )
        .field(blocks("content").block(text_block()))
        .field(
            text("mayCrash")
                .before_export(|args: FieldTransformArgs| {
                    crash_or_add(&args, "beforeExport", "_exported")
                })
                .before_import(|args: FieldTransformArgs| {
                    crash_or_add(&args, "beforeImport", "_imported")
                }),
        )
        .field(
            row().field(
                text("rowField")
                    .before_export(|args: FieldTransformArgs| with_suffix(&args, "_row_exported"))
                    .before_import(|args: FieldTransformArgs| with_suffix(&args, "_row_imported")),
            ),
        )
        .field(
            collapsible("Collapsible Section").field(
                text("collapsibleField")
                    .before_export(|args: FieldTransformArgs| {
                        with_suffix(&args, "_collapsible_exported")
                    })
                    .before_import(|args: FieldTransformArgs| {
                        with_suffix(&args, "_collapsible_imported")
                    }),
            ),
        )
        .field(
            group("metadata")
                .field(
                    text("slugFromTitle").before_import(|args: FieldTransformArgs| {
                        let title = args.data.get("title").and_then(Value::as_str);
                        match title.filter(|_| !args.value.is_truthy()) {
                            Some(title) => title
                                .to_lowercase()
                                .split_whitespace()
                                .collect::<Vec<_>>()
                                .join("-")
                                .into(),
                            None => args.value.clone(),
                        }
                    }),
                )
                .field(
                    text("siblingEcho").before_import(|args: FieldTransformArgs| {
                        let slug = args
                            .sibling_data
                            .get("slugFromTitle")
                            .and_then(Value::as_str);
                        match slug.filter(|slug| !slug.is_empty()) {
                            Some(slug) => {
                                format!("{}:{slug}", args.value.as_str().unwrap_or_default()).into()
                            }
                            None => args.value.clone(),
                        }
                    }),
                ),
        )
        .versions(false)
}

fn text_block() -> Block {
    Block::new("textBlock").field(
        text("body")
            .before_export(|args: FieldTransformArgs| with_suffix(&args, " block_exported"))
            .before_import(|args: FieldTransformArgs| with_suffix(&args, "_block_imported")),
    )
}
