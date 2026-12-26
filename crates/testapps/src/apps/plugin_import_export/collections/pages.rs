use cargohold::{
    Block, Collection, CollectionAdmin, CollectionVersions, FieldAdmin, Label, Labels, Timezone,
    Value, array, blocks, checkbox, code, collapsible, date, email, group,
    js::{Assign, Js, Prop},
    json, number,
    plugins::import_export::{FieldTransformArgs, ImportExportField},
    point, radio, relationship, rich_text, select, tab, tabs, text, textarea, unnamed_tab, upload,
};

pub fn pages() -> Collection {
    Collection::new("pages")
        .labels(Labels::new(
            Label::languages([("en", "Page"), ("es", "Página")]),
            Label::languages([("en", "Pages"), ("es", "Páginas")]),
        ))
        .admin(CollectionAdmin::new().use_as_title("title").group_by(true))
        .versions(CollectionVersions::new().drafts(true))
        .field(
            text("title")
                .label(Label::languages([
                    ("en", "Title"),
                    ("es", "Título"),
                    ("de", "Titel"),
                ]))
                .required(),
        )
        .field(text("localized").localized())
        .field(
            text("custom")
                .default_value("my custom csv transformer")
                .before_export(|args: FieldTransformArgs| {
                    Some(Value::from(format!("{} toCSV", args.value.to_text())))
                }),
        )
        .field(
            relationship("customRelationship", "users")
                .before_export(custom_relationship_before_export)
                .before_import(custom_relationship_before_import),
        )
        .field(
            relationship("customRelNameEmail", "users")
                .before_export(custom_rel_name_email_before_export),
        )
        .field(
            relationship("customRelIdName", "users")
                .before_export(custom_rel_id_name_before_export),
        )
        .field(
            group("group")
                .field(text("value").default_value("group value"))
                .field(text("ignore"))
                .field(array("array").field(text("field1")).field(text("field2")))
                .field(
                    text("custom")
                        .default_value("my custom csv transformer")
                        .before_export(|args: FieldTransformArgs| {
                            Some(Value::from(format!("{} toCSV", args.value.to_text())))
                        }),
                ),
        )
        .field(
            tabs()
                .tab(
                    unnamed_tab("No Name").field(
                        text("tabToCSV")
                            .default_value("my custom csv transformer")
                            .before_export(|args: FieldTransformArgs| {
                                Some(Value::from(format!("{} toCSV", args.value.to_text())))
                            }),
                    ),
                )
                .tab(
                    tab("namedTab").field(
                        text("tabToCSV")
                            .admin(FieldAdmin::new().description("Field inside a named tab"))
                            .default_value("my custom csv transformer")
                            .before_export(|args: FieldTransformArgs| {
                                Some(Value::from(format!("{} toCSV", args.value.to_text())))
                            }),
                    ),
                ),
        )
        .field(array("array").field(text("field1")).field(text("field2")))
        .field(
            blocks("blocks")
                .block(hero())
                .block(content())
                .block(faq_section()),
        )
        .field(relationship("author", "users"))
        .field(text("virtualRelationship").virtual_path("author.name"))
        .field(
            text("virtual")
                .virtual_field()
                .after_read(|_| json!("virtual value")),
        )
        .field(number("hasManyNumber").has_many(true))
        .field(json("jsonField"))
        .field(rich_text("richTextField"))
        .field(relationship("relationship", "users"))
        .field(text("excerpt").label("Excerpt"))
        .field(date("date").admin(
            FieldAdmin::new().description("Date field for testing export/import timezone handling"),
        ))
        .field(
            date("dateWithTimezone")
                .timezone(Timezone::Enabled(true))
                .admin(
                    FieldAdmin::new()
                        .description("Date field for testing export/import timezone handling"),
                ),
        )
        .field(relationship("hasOnePolymorphic", ["users", "posts"]).has_many(false))
        .field(relationship("hasManyPolymorphic", ["users", "posts"]).has_many(true))
        .field(relationship("hasManyMonomorphic", "posts").has_many(true))
        .field(collapsible("Collapsible Field").field(text("textFieldInCollapsible")))
        .field(checkbox("checkbox"))
        .field(select(
            "select",
            [
                ("option1", "Option 1"),
                ("option2", "Option 2"),
                ("option3", "Option 3"),
            ],
        ))
        .field(
            select(
                "selectHasMany",
                [
                    ("tagA", "Tag A"),
                    ("tagB", "Tag B"),
                    ("tagC", "Tag C"),
                    ("tagD", "Tag D"),
                ],
            )
            .has_many(true),
        )
        .field(radio(
            "radio",
            [
                ("radio1", "Radio 1"),
                ("radio2", "Radio 2"),
                ("radio3", "Radio 3"),
            ],
        ))
        .field(email("email"))
        .field(textarea("textarea"))
        .field(code("code").admin(FieldAdmin::new().language("javascript")))
        .field(point("point"))
        .field(text("textHasMany").has_many(true))
        .field(upload("upload", "media"))
}

fn custom_relationship_before_export(args: FieldTransformArgs) -> Option<Value> {
    if args.value.is_truthy()
        && args.value.type_of() == "object"
        && args.value.has("id")
        && args.value.has("email")
    {
        args.sibling_data
            .assign(&format!("{}_id", args.column_name), args.value.prop("id"));
        args.sibling_data.assign(
            &format!("{}_email", args.column_name),
            args.value.prop("email"),
        );
    }
    None
}

fn custom_relationship_before_import(args: FieldTransformArgs) -> Option<Value> {
    let id = args.data.prop(&format!("{}_id", args.column_name)).cloned();
    if id.is_truthy() {
        return id;
    }
    None
}

fn custom_rel_name_email_before_export(args: FieldTransformArgs) -> Option<Value> {
    if args.value.is_truthy()
        && args.value.type_of() == "object"
        && args.value.has("name")
        && args.value.has("email")
    {
        args.sibling_data.assign(
            &format!("{}_name", args.column_name),
            args.value.prop("name"),
        );
        args.sibling_data.assign(
            &format!("{}_email", args.column_name),
            args.value.prop("email"),
        );
    }
    None
}

fn custom_rel_id_name_before_export(args: FieldTransformArgs) -> Option<Value> {
    if args.value.is_truthy()
        && args.value.type_of() == "object"
        && args.value.has("id")
        && args.value.has("name")
    {
        args.sibling_data
            .assign(&format!("{}_id", args.column_name), args.value.prop("id"));
        args.sibling_data.assign(
            &format!("{}_locationName", args.column_name),
            args.value.prop("name"),
        );
    }
    None
}

fn hero() -> Block {
    Block::new("hero").field(text("title"))
}

fn content() -> Block {
    Block::new("content").field(rich_text("richText"))
}

fn faq_section() -> Block {
    Block::new("faqSection").field(
        array("faqs")
            .field(text("question"))
            .field(rich_text("answer")),
    )
}
