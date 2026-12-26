use cargohold::{
    Block, Collection, CollectionAdmin, Error, Field, Result, Value, array, blocks, collapsible,
    group,
    js::{Assign, Js, Prop, pattern},
    number,
    plugins::import_export::{FieldTransformArgs, ImportExportField},
    row, tab, tabs, text,
};

fn email_field_with_hooks() -> Field {
    text("email")
        .before_export(email_before_export)
        .before_import(email_before_import)
        .into()
}

fn email_before_export(args: FieldTransformArgs) -> Option<Value> {
    if args.value.type_of() == "string" {
        return args.value.lower_case().to_json();
    }
    args.value.to_json()
}

fn email_before_import(args: FieldTransformArgs) -> Option<Value> {
    if args.value.type_of() == "string" {
        return args.value.lower_case().to_json();
    }
    args.value.to_json()
}

pub fn posts_with_field_hooks() -> Collection {
    Collection::new("posts-with-field-hooks")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(text("secret"))
        .field(number("count"))
        .field(
            text("customExport")
                .before_export(custom_export_before_export)
                .default_value("raw value"),
        )
        .field(text("customImport").before_import(custom_import_before_import))
        .field(email_field_with_hooks())
        .field(
            group("group").field(
                tabs().tab(
                    tab("namedTab").field(
                        text("deepField")
                            .before_export(|args: FieldTransformArgs| {
                                Some(Value::from(format!(
                                    "{} deep_exported",
                                    args.value.to_text()
                                )))
                            })
                            .default_value("deep value"),
                    ),
                ),
            ),
        )
        .field(
            array("items").field(
                text("note")
                    .before_export(|args: FieldTransformArgs| {
                        if args.value.type_of() == "string" {
                            Some(Value::from(format!(
                                "{} array_exported",
                                args.value.to_text()
                            )))
                        } else {
                            args.value.to_json()
                        }
                    })
                    .before_import(|args: FieldTransformArgs| {
                        if args.value.type_of() == "string" {
                            Some(Value::from(format!(
                                "{}_array_imported",
                                args.value.to_text()
                            )))
                        } else {
                            args.value.to_json()
                        }
                    }),
            ),
        )
        .field(blocks("content").block(text_block()))
        .field(
            text("mayCrash")
                .before_export(may_crash_before_export)
                .before_import(may_crash_before_import),
        )
        .field(
            row().field(
                text("rowField")
                    .before_export(|args: FieldTransformArgs| {
                        if args.value.type_of() == "string" {
                            Some(Value::from(format!(
                                "{}_row_exported",
                                args.value.to_text()
                            )))
                        } else {
                            args.value.to_json()
                        }
                    })
                    .before_import(|args: FieldTransformArgs| {
                        if args.value.type_of() == "string" {
                            Some(Value::from(format!(
                                "{}_row_imported",
                                args.value.to_text()
                            )))
                        } else {
                            args.value.to_json()
                        }
                    }),
            ),
        )
        .field(
            collapsible("Collapsible Section").field(
                text("collapsibleField")
                    .before_export(|args: FieldTransformArgs| {
                        if args.value.type_of() == "string" {
                            Some(Value::from(format!(
                                "{}_collapsible_exported",
                                args.value.to_text()
                            )))
                        } else {
                            args.value.to_json()
                        }
                    })
                    .before_import(|args: FieldTransformArgs| {
                        if args.value.type_of() == "string" {
                            Some(Value::from(format!(
                                "{}_collapsible_imported",
                                args.value.to_text()
                            )))
                        } else {
                            args.value.to_json()
                        }
                    }),
            ),
        )
        .field(
            group("metadata")
                .field(text("slugFromTitle").before_import(slug_from_title_before_import))
                .field(text("siblingEcho").before_import(sibling_echo_before_import)),
        )
        .versions(false)
}

fn custom_export_before_export(args: FieldTransformArgs) -> Option<Value> {
    args.sibling_data.assign(
        &format!("{}_format", args.column_name),
        args.format.as_str(),
    );
    Some(Value::from(format!("{} exported", args.value.to_text())))
}

fn custom_import_before_import(args: FieldTransformArgs) -> Option<Value> {
    if args.value.type_of() == "string" {
        return Some(Value::from(format!(
            "{}_imported_{}",
            args.value.to_text(),
            args.format.as_str()
        )));
    }
    args.value.to_json()
}

fn text_block() -> Block {
    Block::new("textBlock").field(
        text("body")
            .before_export(|args: FieldTransformArgs| {
                if args.value.type_of() == "string" {
                    Some(Value::from(format!(
                        "{} block_exported",
                        args.value.to_text()
                    )))
                } else {
                    args.value.to_json()
                }
            })
            .before_import(|args: FieldTransformArgs| {
                if args.value.type_of() == "string" {
                    Some(Value::from(format!(
                        "{}_block_imported",
                        args.value.to_text()
                    )))
                } else {
                    args.value.to_json()
                }
            }),
    )
}

fn may_crash_before_export(args: FieldTransformArgs) -> Result<Option<Value>> {
    if args.value.is("CRASH") {
        return Err(
            Error::internal("Field-level beforeExport hook intentionally crashed")
                .with_name("Error"),
        );
    }
    if args.value.type_of() == "string" {
        Ok(Some(Value::from(format!(
            "{}_exported",
            args.value.to_text()
        ))))
    } else {
        Ok(args.value.to_json())
    }
}

fn may_crash_before_import(args: FieldTransformArgs) -> Result<Option<Value>> {
    if args.value.is("CRASH") {
        return Err(
            Error::internal("Field-level beforeImport hook intentionally crashed")
                .with_name("Error"),
        );
    }
    if args.value.type_of() == "string" {
        Ok(Some(Value::from(format!(
            "{}_imported",
            args.value.to_text()
        ))))
    } else {
        Ok(args.value.to_json())
    }
}

fn slug_from_title_before_import(args: FieldTransformArgs) -> Option<Value> {
    if args.value.type_of() == "string" && args.value.length().to_number() > 0.0 {
        return args.value.to_json();
    }
    if args.data.prop("title").type_of() == "string" {
        return args
            .data
            .prop("title")
            .lower_case()
            .replaced(pattern!(r"\s+", "g"), "-")
            .to_json();
    }
    args.value.to_json()
}

fn sibling_echo_before_import(args: FieldTransformArgs) -> Option<Value> {
    if args.sibling_data.prop("slugFromTitle").type_of() == "string"
        && args.sibling_data.prop("slugFromTitle").length().to_number() > 0.0
    {
        return Some(Value::from(format!(
            "{}:{}",
            args.value.defined_or("").to_text(),
            args.sibling_data.prop("slugFromTitle").to_text()
        )));
    }
    args.value.to_json()
}
