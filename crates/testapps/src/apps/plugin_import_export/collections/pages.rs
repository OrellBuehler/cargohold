use cargohold::{
    Block, Collection, CollectionAdmin, CollectionVersions, FieldAdmin, Label, Labels, Timezone,
    array, blocks, checkbox, code, collapsible, date, email, group,
    js::{Js, Prop},
    json, number,
    plugins::import_export::{FieldTransformArgs, ImportExportField},
    point, radio, relationship, rich_text, select, tab, tabs, text, textarea, unnamed_tab, upload,
};

fn to_csv(args: FieldTransformArgs) -> String {
    format!("{} toCSV", args.value.to_text())
}

fn add_columns(args: FieldTransformArgs, columns: [(&str, &str); 2]) {
    let [first, second] = columns.map(|(name, _)| args.value.prop(name));
    let (Some(first), Some(second)) = (first, second) else {
        return;
    };
    for ((_, column), value) in columns.into_iter().zip([first, second]) {
        let column = format!("{}_{column}", args.column_name);
        args.sibling_data.insert(column, value.clone());
    }
}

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
                .before_export(to_csv),
        )
        .field(
            relationship("customRelationship", "users")
                .before_export(|args: FieldTransformArgs| {
                    add_columns(args, [("id", "id"), ("email", "email")])
                })
                .before_import(|args: FieldTransformArgs| {
                    let id = args.data.prop(&*format!("{}_id", args.column_name));
                    id.filter(|id| id.is_truthy()).cloned()
                }),
        )
        .field(relationship("customRelNameEmail", "users").before_export(
            |args: FieldTransformArgs| add_columns(args, [("name", "name"), ("email", "email")]),
        ))
        .field(relationship("customRelIdName", "users").before_export(
            |args: FieldTransformArgs| add_columns(args, [("id", "id"), ("name", "locationName")]),
        ))
        .field(
            group("group")
                .field(text("value").default_value("group value"))
                .field(text("ignore"))
                .field(array("array").field(text("field1")).field(text("field2")))
                .field(
                    text("custom")
                        .default_value("my custom csv transformer")
                        .before_export(to_csv),
                ),
        )
        .field(
            tabs()
                .tab(
                    unnamed_tab("No Name").field(
                        text("tabToCSV")
                            .default_value("my custom csv transformer")
                            .before_export(to_csv),
                    ),
                )
                .tab(
                    tab("namedTab").field(
                        text("tabToCSV")
                            .admin(FieldAdmin::new().description("Field inside a named tab"))
                            .default_value("my custom csv transformer")
                            .before_export(to_csv),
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
