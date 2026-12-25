use cargohold_contracts::{
    BlockRef, Config, DefaultValue, Field, FieldKind, FilterOptions, Label, Toggle, Value, json,
    slug,
};

fn read(data: Value) -> Config {
    serde_json::from_value(data).unwrap()
}

#[test]
fn an_app_definition_is_read_from_data() {
    let function = json!({ "$function": true });
    let config = read(json!({
        "db": { "$adapter": "postgres", "defaultIDType": "text" },
        "localization": { "defaultLocale": "en", "locales": ["en", { "code": "de", "label": "Deutsch" }] },
        "blocks": [{ "slug": "quote", "fields": [] }],
        "collections": [{
            "slug": "posts",
            "access": { "read": function },
            "versions": { "drafts": true },
            "hooks": { "beforeChange": [function] },
            "endpoints": [{ "path": "/x", "method": "get", "handler": function }],
            "admin": { "listSearchableFields": "title" },
            "fields": [
                { "name": "title", "type": "text", "required": true, "label": false, "defaultValue": function },
                { "name": "author", "type": "relationship", "relationTo": ["users"], "filterOptions": function },
                { "name": "layout", "type": "blocks", "blocks": ["quote", { "slug": "text", "fields": [] }] },
                { "type": "tabs", "tabs": [{ "label": "One", "fields": [{ "name": "body", "type": "richText", "editor": function }] }] },
            ],
        }],
    }));

    assert!(config.db.default_id_type() == cargohold_contracts::IdType::Text);
    let posts = &config.collections[0];
    assert!(posts.timestamps);
    assert!(posts.access.read.is_some());
    assert_eq!(posts.admin.list_searchable_fields, ["title"]);
    assert!(matches!(&posts.versions, Toggle::Enabled(versions) if versions.drafts.is_enabled()));

    let [title, author, layout, tabs] = &posts.fields[..] else {
        panic!("four fields");
    };
    assert!(title.required && matches!(title.label, Some(Label::Hidden)));
    assert!(matches!(
        title.default_value,
        Some(DefaultValue::Function(_))
    ));
    assert!(matches!(
        &author.kind,
        FieldKind::Relationship(author)
            if author.relation_to.is_polymorphic()
                && matches!(author.filter_options, Some(FilterOptions::Function(_)))
    ));
    assert!(matches!(
        &layout.kind,
        FieldKind::Blocks(layout)
            if matches!(&layout.blocks[..], [BlockRef::Slug(_), BlockRef::Block(_)])
    ));
    assert_eq!(tabs.fields()[0].fields()[0].name(), Some("body"));

    let data = json!(config);
    assert_eq!(json!(read(data.clone())), data);
}

#[test]
fn a_wrong_field_is_named() {
    let error = serde_json::from_value::<Config>(json!({
        "db": { "$adapter": "postgres" },
        "globals": [{ "slug": "menu", "fields": [{ "name": "items", "type": "list" }] }],
    }))
    .unwrap_err()
    .to_string();
    assert!(error.contains("items") && error.contains("list"), "{error}");
}

#[test]
fn a_slug_is_required_unique_and_indexed_by_default() {
    let from_data: Vec<Field> = serde_json::from_value(json!([
        { "name": "slug", "type": "slug" },
        { "name": "slug", "type": "slug", "required": false, "unique": false },
    ]))
    .unwrap();
    let built = [
        slug("slug").into(),
        slug("slug").optional().not_unique().into(),
    ];
    for fields in [&from_data[..], &built] {
        let flags = fields
            .iter()
            .map(|field| (field.index, field.required, field.unique));
        assert!(flags.eq([(true, true, true), (true, false, false)]));
    }
}
