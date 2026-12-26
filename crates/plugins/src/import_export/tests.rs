use std::sync::{Arc, Mutex};

use cargohold_contracts::{
    Block, Document, Field, FlattenedField, SanitizedConfig, Settings, Value, array, blocks, date,
    document, flatten_fields, group, json, number, relationship, rich_text, text,
};

use super::{
    FieldTransformArgs, Format, ImportExportField,
    columns::{PathPattern, SchemaColumns},
    csv::{self, Table},
    fields::{Transforms, export_transforms, import_transforms},
    flatten::flatten,
    unflatten::unflatten,
};

fn fields(fields: impl IntoIterator<Item = Field>) -> Vec<FlattenedField> {
    flatten_fields(&Vec::from_iter(fields))
}

fn read(row: Document, fields: &[FlattenedField]) -> Value {
    read_with(row, fields, &Transforms::new())
}

fn read_with(row: Document, fields: &[FlattenedField], transforms: &Transforms) -> Value {
    let table = Table {
        columns: row.keys().cloned().collect(),
        rows: vec![row],
    };
    let mut documents = unflatten(&table, fields, transforms);
    documents.pop().map_or(Value::Null, Value::Object)
}

fn rows(text: impl AsRef<[u8]>) -> Value {
    let table = csv::parse(text.as_ref()).unwrap();
    table.rows.into_iter().map(Value::Object).collect()
}

fn joined(args: &FieldTransformArgs, end: &str) -> String {
    format!("{}{end}", args.value.as_str().unwrap_or_default())
}

#[test]
fn csv_cells_get_their_types() {
    let cases = [
        (
            "numbers,ids\n\"1,2,3,5,8\",\"id1,id2,id3\"",
            json!([{ "numbers": "1,2,3,5,8", "ids": "id1,id2,id3" }]),
        ),
        (
            "single,decimal\n\"42\",\"2.25\"",
            json!([{ "single": 42, "decimal": 2.25 }]),
        ),
        (
            "bool1,bool2,notBool\n\"true\",\"false\",\"True\"",
            json!([{ "bool1": true, "bool2": false, "notBool": "True" }]),
        ),
        (
            "field1,field2\n\"\",\"value\"",
            json!([{ "field2": "value" }]),
        ),
        (
            "field1,field2,field3\n\"null\",\"NULL\",\"Null\"",
            json!([{ "field1": null, "field2": null, "field3": "Null" }]),
        ),
        (
            "numbers\n\" 10 , 20 , 30 \"",
            json!([{ "numbers": " 10 , 20 , 30 " }]),
        ),
        (
            "id\n\"507f1f77bcf86cd799439011\"",
            json!([{ "id": "507f1f77bcf86cd799439011" }]),
        ),
        (
            "field\n\"value1\"\n\n\"value2\"\n\n",
            json!([{ "field": "value1" }, { "field": "value2" }]),
        ),
        (
            "\u{feff}id,createdAt\r\ntest,2026-02-11T21:03:39.020Z\r\n",
            json!([{ "id": "test", "createdAt": "2026-02-11T21:03:39.020Z" }]),
        ),
        (
            "text\n\"two\nlines, \"\"quoted\"\"\"",
            json!([{ "text": "two\nlines, \"quoted\"" }]),
        ),
        ("zip,big\n007,1e3", json!([{ "zip": "007", "big": "1e3" }])),
    ];
    for (text, expected) in cases {
        assert_eq!(rows(text), expected, "{text}");
    }
    let wide: Vec<_> = "\u{feff}a\nü"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(rows(wide), json!([{ "a": "ü" }]));
}

#[test]
fn broken_csv_is_an_error() {
    let message = |text: &str| csv::parse(text.as_bytes()).unwrap_err().message.clone();
    assert_eq!(
        message("field1,field2\n\"value1"),
        "Quote Not Closed: the parsing is finished with an opening quote at line 2"
    );
    assert_eq!(
        message("a,b\n1"),
        "Invalid Record Length: columns length is 2, got 1 on line 2"
    );
    assert!(message("a\nb\"c\"").starts_with("Invalid Opening Quote"));
    assert!(message("a\n\"b\"c").starts_with("Invalid Closing Quote"));
}

#[test]
fn formulas_become_text() {
    let formulas = [
        "=Quarterly total",
        "+Projected increase",
        "-Adjustment",
        "@Owner",
        "\tIndented value",
        "\nLine feed value",
        " =Indented total",
        "＝Localized total",
        "＋Localized increase",
        "－Localized adjustment",
        "＠Localized owner",
    ];
    let documents = formulas.iter().map(|text| document! { "-a": *text });
    let mut documents: Vec<_> = documents.collect();
    documents.push(document! { "-a": "'=Quarterly total" });
    documents.push(document! { "-a": -42 });
    let mut expected: Vec<_> = formulas.iter().map(|text| format!("'{text}")).collect();
    expected.push("'=Quarterly total".into());
    let text = csv::write(&["-a".into()], &documents, true);
    let table = csv::parse(text.as_bytes()).unwrap();
    assert_eq!(table.columns, ["'-a"]);
    let mut cells = table.rows.iter().map(|row| row["'-a"].clone());
    for text in expected {
        assert_eq!(cells.next(), Some(text.into()));
    }
    assert_eq!(cells.next(), Some((-42).into()));
}

#[test]
fn lists_of_numbers_are_read() {
    let fields = fields([number("n").has_many(true).into()]);
    let cases = [
        (document! { "n": "1,2,3,5,8" }, json!([1, 2, 3, 5, 8])),
        (document! { "n": " 10 , 20 , 30 " }, json!([10, 20, 30])),
        (document! { "n": "1,,3,,5" }, json!([1, 3, 5])),
        (document! { "n": 42 }, json!([42])),
        (document! { "n": "42" }, json!([42])),
        (
            document! { "n_0": 1, "n_1": null, "n_2": "", "n_3": 3 },
            json!([1, 3]),
        ),
        (document! { "n": null }, json!([])),
    ];
    for (row, expected) in cases {
        assert_eq!(read(row, &fields), json!({ "n": expected }));
    }
}

#[test]
fn relationships_are_read() {
    let many = fields([relationship("r", "posts").has_many(true).into()]);
    let cases = [
        (
            document! { "r": "id1,id2,id3" },
            json!(["id1", "id2", "id3"]),
        ),
        (document! { "r": " id1 ,, id3 " }, json!(["id1", "id3"])),
        (document! { "r": "single" }, json!(["single"])),
        (
            document! { "r_0": "id1", "r_1": "id2" },
            json!(["id1", "id2"]),
        ),
        (
            document! { "r_0_id": "id1", "r_1_id": "id2" },
            json!([{ "id": "id1" }, { "id": "id2" }]),
        ),
    ];
    for (row, expected) in cases {
        assert_eq!(read(row, &many), json!({ "r": expected }));
    }

    let polymorphic = fields([relationship("p", ["posts", "pages"]).into()]);
    let cases = [
        (
            document! { "p_id": "123", "p_relationTo": "posts" },
            json!({ "p": { "relationTo": "posts", "value": "123" } }),
        ),
        (
            document! { "p_id": null, "p_relationTo": null },
            json!({ "p": null }),
        ),
        (document! { "p_relationTo": "posts" }, json!(null)),
        (document! { "p_id": "123" }, json!(null)),
    ];
    for (row, expected) in cases {
        assert_eq!(read(row, &polymorphic), expected);
    }

    let many = fields([relationship("p", ["posts", "pages"]).has_many(true).into()]);
    let post = json!({ "relationTo": "posts", "value": "p1" });
    let page = json!({ "relationTo": "pages", "value": "p2" });
    let cases = [
        (
            document! { "p_1_id": "p1", "p_1_relationTo": "posts" },
            json!([post]),
        ),
        (
            document! {
                "p_0_id": "", "p_0_relationTo": "", "p_1_id": "p1", "p_1_relationTo": "posts",
            },
            json!([post]),
        ),
        (
            document! {
                "p_0_id": "p1", "p_0_relationTo": "posts",
                "p_1_id": null, "p_1_relationTo": null,
                "p_2_id": "p2", "p_2_relationTo": "pages",
            },
            json!([post, page]),
        ),
        (
            document! {
                "p_0_id": null, "p_0_relationTo": null, "p_1_id": "", "p_1_relationTo": "",
            },
            json!([]),
        ),
    ];
    for (row, expected) in cases {
        assert_eq!(read(row, &many), json!({ "p": expected }));
    }
}

#[test]
fn nested_columns_are_read() {
    let hero = Block::new("hero")
        .field(text("title"))
        .field(text("subtitle"));
    let words = Block::new("text").field(text("content"));
    let fields = fields([
        text("title").localized().into(),
        blocks("blocks").blocks([hero, words]).into(),
        array("items")
            .field(text("name"))
            .field(number("value"))
            .into(),
        group("group")
            .field(text("field1"))
            .field(text("field2"))
            .into(),
    ]);
    let cases = [
        (
            document! { "title_en": "English", "title_es": "Título" },
            json!({ "title": { "en": "English", "es": "Título" } }),
        ),
        (
            document! {
                "blocks_0_hero_title": "Title",
                "blocks_0_hero_blockType": "hero",
                "blocks_1_text_content": "Content",
                "blocks_1_text_blockType": "text",
            },
            json!({ "blocks": [
                { "blockType": "hero", "title": "Title" },
                { "blockType": "text", "content": "Content" },
            ] }),
        ),
        (
            document! {
                "items_0_name": "Item 1",
                "items_0_value": 10,
                "items_10_name": "Item 3",
                "items_2_name": "Item 2",
            },
            json!({ "items": [
                { "name": "Item 1", "value": 10 },
                { "name": "Item 2" },
                { "name": "Item 3" },
            ] }),
        ),
        (
            document! { "group_field1": "Value 1", "group_field2": null },
            json!({ "group": { "field1": "Value 1", "field2": null } }),
        ),
        (
            document! { "field1": null, "field2": "value" },
            json!({ "field1": null, "field2": "value" }),
        ),
        (Document::new(), json!(null)),
    ];
    for (row, expected) in cases {
        assert_eq!(read(row, &fields), expected);
    }
}

#[test]
fn lists_inside_blocks_are_read() {
    let faq = array("faqs")
        .field(text("question"))
        .field(rich_text("answer"));
    let section = Block::new("faqSection").field(faq);
    let fields = fields([blocks("content").blocks([section]).into()]);
    let answer = json!({ "root": { "type": "root", "version": 1, "children": [{
        "type": "paragraph", "version": 1, "children": [{ "type": "text", "text": "porksum" }],
    }] } });
    let row = document! {
        "content_0_faqSection_id": "6a1714b81e5f4cdbb51f18b1",
        "content_0_faqSection_faqs_0_id": "6a1714c01e5f4cdbb51f18b2",
        "content_0_faqSection_faqs_0_question": "ipsum",
        "content_0_faqSection_faqs_0_answer": answer.to_string(),
        "content_0_faqSection_blockType": "faqSection",
    };
    assert_eq!(
        read_with(row, &fields, &import_transforms(&fields)),
        json!({ "content": [{
            "blockType": "faqSection",
            "faqs": [{
                "answer": answer,
                "id": "6a1714c01e5f4cdbb51f18b2",
                "question": "ipsum",
            }],
            "id": "6a1714b81e5f4cdbb51f18b1",
        }] })
    );
}

#[test]
fn field_functions_change_imported_values() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let own = seen.clone();
    let year = text("2024").before_import(move |args: FieldTransformArgs| {
        let row = (args.data.clone(), args.sibling_doc.clone());
        own.lock().unwrap().push((args.column_name.to_owned(), row));
        joined(&args, "-changed")
    });
    let fields = fields([array("archives").field(year).into()]);
    let row = document! { "archives_0_2024": "raw" };
    assert_eq!(
        read_with(row.clone(), &fields, &import_transforms(&fields)),
        json!({ "archives": [{ "2024": "raw-changed" }] })
    );
    assert_eq!(
        *seen.lock().unwrap(),
        [("archives_0_2024".into(), (row.clone(), row))]
    );
}

#[test]
fn field_functions_change_exported_values() {
    let slug = || text("slug").before_export(|args: FieldTransformArgs| joined(&args, "-child"));
    let flat = |field: Field, data: Document| {
        let transforms = export_transforms(&fields([field]));
        Value::Object(flatten(&data, &[], &transforms))
    };
    let data = || document! { "meta": { "slug": "raw" } };

    let whole = group("meta")
        .field(slug())
        .before_export(|args: FieldTransformArgs| {
            let slug = format!("{}-parent", args.value["slug"].as_str().unwrap());
            json!({ "slug": slug })
        });
    assert_eq!(
        flat(whole.into(), data()),
        json!({ "meta_slug": "raw-parent-child" })
    );

    let nothing = group("meta")
        .field(slug())
        .before_export(|_: FieldTransformArgs| None);
    assert_eq!(
        flat(nothing.into(), data()),
        json!({ "meta_slug": "raw-child" })
    );

    let words = group("meta")
        .field(slug())
        .before_export(|_: FieldTransformArgs| "words");
    assert_eq!(flat(words.into(), data()), json!({ "meta": "words" }));

    let tag = array("tag")
        .field(slug())
        .before_export(|_: FieldTransformArgs| None);
    assert_eq!(
        flat(
            tag.into(),
            document! { "tag_meta": "first", "tag": ["a", "b"] }
        ),
        json!({ "tag_meta": "first", "tag_0": "a", "tag_1": "b" })
    );

    let items = array("items")
        .field(slug())
        .before_export(|args: FieldTransformArgs| {
            let items = args.value.as_array().unwrap().iter();
            let items = items.map(|item| format!("{}-parent", item["slug"].as_str().unwrap()));
            Some(items.map(|slug| json!({ "slug": slug })).collect::<Value>())
        });
    assert_eq!(
        flat(
            items.into(),
            document! { "items": [{ "slug": "a" }, { "slug": "b" }] }
        ),
        json!({ "items_0_slug": "a-parent-child", "items_1_slug": "b-parent-child" })
    );

    let name = text("fullName").before_export(|args: FieldTransformArgs| {
        let part = |name: &str| args.sibling_doc[name].as_str().unwrap();
        format!("{} {}", part("firstName"), part("lastName"))
    });
    let person = document! { "firstName": "Ada", "fullName": "-", "lastName": "Lovelace" };
    assert_eq!(flat(name.into(), person)["fullName"], "Ada Lovelace");
}

#[test]
fn exported_references_are_ids() {
    let fields = fields([
        relationship("one", "posts").into(),
        relationship("many", "posts").has_many(true).into(),
        relationship("any", ["posts", "pages"]).into(),
        relationship("all", ["posts", "pages"])
            .has_many(true)
            .into(),
        rich_text("text").into(),
    ]);
    let data = document! {
        "one": { "id": 1, "title": "One" },
        "many": [{ "id": 2 }, 3],
        "any": { "relationTo": "posts", "value": { "id": 4 } },
        "all": [
            { "relationTo": "posts", "value": null },
            { "relationTo": "pages", "value": 5 },
        ],
        "text": { "root": {} },
    };
    assert_eq!(
        Value::Object(flatten(&data, &[], &export_transforms(&fields))),
        json!({
            "one": 1,
            "many_0_id": 2,
            "many_1_id": 3,
            "any_id": 4,
            "any_relationTo": "posts",
            "all_1_id": 5,
            "all_1_relationTo": "pages",
            "text": "{\"root\":{}}",
        })
    );
    let selected = ["any".into(), "one".into()];
    let row = flatten(&data, &selected, &export_transforms(&fields));
    assert_eq!(
        row.keys().collect::<Vec<_>>(),
        ["any_id", "any_relationTo", "one"]
    );
}

#[test]
fn columns_follow_the_fields() {
    let hidden = text("hidden").disable_import_export();
    let hero = Block::new("hero").field(text("id")).field(text("title"));
    let fields = fields([
        text("title").localized().into(),
        hidden.into(),
        array("items").field(text("name")).into(),
        blocks("layout").blocks([hero]).into(),
        relationship("any", ["posts", "pages"]).into(),
        relationship("many", "posts").has_many(true).into(),
        date("createdAt").into(),
    ]);
    let names = |selected: &[&str], disabled: &[&str], locales: &[&str]| {
        let texts =
            |texts: &[&str]| -> Vec<_> { texts.iter().copied().map(String::from).collect() };
        let columns = SchemaColumns {
            disabled: &texts(disabled),
            fields: &fields,
            locales: &texts(locales),
            selected: &texts(selected),
        };
        columns.names()
    };
    assert_eq!(
        names(&[], &["items.name"], &["en", "de"]),
        [
            "id",
            "title_en",
            "title_de",
            "items_0_name",
            "layout_0_hero_blockType",
            "layout_0_hero_id",
            "layout_0_hero_title",
            "any_relationTo",
            "any_id",
            "many_0",
            "createdAt",
        ]
    );
    assert_eq!(
        names(&["createdAt", "any", "title"], &["title"], &[]),
        ["createdAt", "any_relationTo", "any_id"]
    );
}

#[test]
fn paths_find_their_columns() {
    let found = |path: &str, column: &str| PathPattern::of_field(path).matches(column);
    for (path, columns) in [
        (
            "items",
            &["items", "items_0", "items_99", "items_0_title"][..],
        ),
        (
            "blocks.content",
            &[
                "blocks_content",
                "blocks_42_content",
                "blocks_1_content_0_value",
            ],
        ),
        (
            "layout.sections.items",
            &["layout_sections_items", "layout_0_sections_1_items_2_title"],
        ),
        ("data.row", &["data_row", "data_0_row_1"]),
        ("_status", &["_status", "_status_0"]),
        ("my_field", &["my_field", "my_field_0"]),
        ("group._status", &["group__status", "group_0__status"]),
        ("meta.at", &["meta_at", "meta_at_tz", "meta_0_at_tz"]),
    ] {
        for column in columns {
            assert!(found(path, column), "{path} {column}");
        }
    }
    for (path, column) in [
        ("title", "titleExtra"),
        ("title", "otherField"),
        ("block", "blocks_0_content"),
        ("block", "blockType"),
        ("meta.title", "meta_titleExtra"),
        ("title", "publishedDate_tz"),
    ] {
        assert!(!found(path, column), "{path} {column}");
    }

    let disabled = |path: &str, column: &str| PathPattern::of_disabled_field(path).matches(column);
    for (path, column) in [
        ("title", "title"),
        ("items", "items_0_title"),
        ("blocks.content", "blocks_content"),
        ("blocks.content", "blocks_0_content"),
        ("blocks.content", "blocks_1_cta_content"),
        ("blocks.content", "blocks_hero_content"),
        ("blocks.content", "blocks_0_hero_content_title"),
        ("layout.sections.items", "layout_0_hero_sections_1_items"),
        ("field1.field2", "field1_0_field2"),
    ] {
        assert!(disabled(path, column), "{path} {column}");
    }
    assert!(!disabled("title", "titleExtra"));
    assert!(!disabled("block", "blocks"));
}

#[test]
fn json_values_change_with_field_functions() {
    let config = SanitizedConfig {
        settings: Settings::default(),
        collections: Vec::new(),
        globals: Vec::new(),
        blocks: Vec::new(),
    };
    let tracked = text("tracked").before_export(|args: FieldTransformArgs| {
        assert_eq!(args.sibling_doc, &document! { "tracked": "original" });
        args.sibling_data.insert("added".into(), true.into());
        joined(&args, "_changed")
    });
    let fields = fields([group("outer").field(tracked).into()]);
    let transforms = super::fields::FieldTransforms {
        config: &config,
        format: Format::Json,
        hook: "beforeExport",
        transforms: &export_transforms(&fields),
    };
    let data = document! { "outer": { "tracked": "original" } };
    assert_eq!(
        Value::Object(transforms.apply(data, &fields)),
        json!({ "outer": { "tracked": "original_changed", "added": true } })
    );
}
