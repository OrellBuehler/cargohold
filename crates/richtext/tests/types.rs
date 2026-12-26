use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use cargohold::{
    Block, BlockRef, Collection, Config, EntityConfig, Field, FieldKind, IdType, Memory, Result,
    SanitizedConfig, SchemaPurpose, Typescript, Value, blocks, config_schema, generate_types,
    group, input_schema, json, number, rich_text, sanitize, text,
};
use cargohold_richtext::{
    Feature, blocks_feature, default_features, heading_feature, lexical, link_feature,
    relationship_feature, upload_feature,
};

fn rich(name: &str, features: impl IntoIterator<Item = Feature>) -> Field {
    rich_text(name).editor(lexical().features(features)).into()
}

fn named(name: &str, interface_name: &str, features: impl IntoIterator<Item = Feature>) -> Field {
    let editor = lexical().features(features).interface_name(interface_name);
    rich_text(name).editor(editor).into()
}

fn link_with(name: &'static str) -> Feature {
    let link = link_feature().fields(move |args| {
        let mut fields = args.default_fields;
        fields.push(text(name).into());
        fields
    });
    link.into()
}

fn relation() -> Feature {
    relationship_feature().into()
}

fn collection(slug: &str, fields: impl IntoIterator<Item = Field>) -> Collection {
    let mut collection = Collection::new(slug);
    collection.fields.extend(fields);
    collection
}

fn finish(
    collections: impl IntoIterator<Item = Collection>,
    has_input_types: bool,
) -> Arc<SanitizedConfig> {
    let mut config = Config::new("secret", Memory);
    config.collections.extend(collections);
    config.settings.typescript.generate_input_types = has_input_types;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    Arc::new(runtime.block_on(sanitize(config)).unwrap().0)
}

fn definitions(collections: impl IntoIterator<Item = Collection>) -> Value {
    let schema = config_schema(&finish(collections, false), IdType::Text);
    schema.unwrap().0["$defs"].clone()
}

fn schema(fields: impl IntoIterator<Item = Field>) -> Result<Value> {
    let collections = [collection("articles", fields), Collection::new("pages")];
    Ok(config_schema(&finish(collections, true), IdType::Text)?.0)
}

fn message(fields: impl IntoIterator<Item = Field>) -> String {
    schema(fields).unwrap_err().to_string()
}

fn names(definitions: &Value) -> Vec<&String> {
    definitions.as_object().unwrap().keys().collect()
}

fn unions(definitions: &Value) -> Vec<&String> {
    let mut names = names(definitions);
    names.retain(|name| name.starts_with("LexicalNodes_"));
    names.sort();
    names
}

fn output_unions(definitions: &Value) -> Vec<&String> {
    let mut names = unions(definitions);
    names.retain(|name| !name.ends_with("_Input"));
    names
}

fn property_names(definition: &Value) -> Vec<&String> {
    let mut names = names(&definition["properties"]);
    names.sort();
    names
}

fn alias(name: &str) -> Value {
    json!({ "$ref": format!("#/$defs/{name}"), "tsType": name })
}

#[test]
fn referenced_blocks_of_the_root_editor_have_their_finished_fields() {
    let config = Config::new("secret", Memory)
        .block(Block::new("rootBlock").field(text("title")))
        .collection(Collection::new("articles").field(rich_text("content")))
        .editor(lexical().features([blocks_feature().block("rootBlock").into()]));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (config, _) = runtime.block_on(sanitize(config)).unwrap();
    let field = config.collections[0].fields.first().unwrap();
    let FieldKind::RichText(kind) = &field.kind else {
        panic!("not a rich text field");
    };
    let sub_fields = kind.editor.as_ref().unwrap().0.sub_fields(&config);
    let block = sub_fields
        .iter()
        .flat_map(|(_, fields)| fields)
        .find_map(|field| match &field.kind {
            FieldKind::Blocks(kind) => kind.blocks.first(),
            _ => None,
        });
    let Some(BlockRef::Block(block)) = block else {
        panic!("the block is not resolved");
    };
    let mut names: Vec<_> = block.fields.iter().filter_map(Field::name).collect();
    names.sort();
    assert_eq!(names, ["blockName", "id", "title"]);
}

#[test]
fn different_blocks_with_one_name_get_their_own_interface() {
    let hero = |field: Field| {
        blocks_feature()
            .block(Block::new("hero").field(field))
            .into()
    };
    let definitions = definitions([collection(
        "collisionTest",
        [
            rich("rt1", [hero(text("title").into())]),
            rich("rt2", [hero(number("subtitle").into())]),
        ],
    )]);
    let mut heroes = names(&definitions);
    heroes.retain(|name| *name == "Hero" || name.starts_with("Hero_") && name.len() == 13);
    assert_eq!(heroes.len(), 2);
    assert_ne!(
        property_names(&definitions[heroes[0]]),
        property_names(&definitions[heroes[1]])
    );
}

#[test]
fn different_link_fields_get_their_own_interface() {
    let definitions = definitions([collection(
        "linkCollisionTest",
        [
            rich("rt1", [link_with("label")]),
            rich("rt2", [link_with("trackingId")]),
        ],
    )]);
    let mut links = names(&definitions);
    links.retain(|name| name.starts_with("LexicalLinkFields_") && name.len() == 26);
    assert_eq!(links.len(), 2);
    assert_ne!(
        property_names(&definitions[links[0]]),
        property_names(&definitions[links[1]])
    );
}

#[test]
fn types_contain_the_extra_fields_of_uploads() {
    let upload = upload_feature().collection("media", [text("caption").into()]);
    let config = finish(
        [
            Collection::new("media").upload(true),
            collection("articles", [rich("content", [upload.into()])]),
        ],
        false,
    );
    let types = generate_types(&config, IdType::Text).unwrap();
    assert!(types.contains("caption"));
}

#[test]
fn types_leave_out_inline_blocks_if_there_are_none() {
    let block = Block::new("myBlock").field(text("title"));
    let content = rich("content", [blocks_feature().block(block).into()]);
    let config = finish([collection("articles", [content])], false);
    let types = generate_types(&config, IdType::Text).unwrap();
    assert!(types.contains("SerializedBlockNode<MyBlock>"));
    let words: String = types.split_whitespace().collect();
    assert!(!words.contains("SerializedInlineBlockNode<{blockType:"));
}

#[test]
fn a_named_block_can_be_in_a_field_and_in_the_editor() {
    let block = || {
        Block::new("mediaBlock")
            .interface_name("MediaBlock")
            .field(text("caption"))
    };
    let definitions = definitions([
        collection("pages", [blocks("layout").block(block()).into()]),
        collection(
            "posts",
            [rich("content", [blocks_feature().block(block()).into()])],
        ),
    ]);
    let names = names(&definitions);
    assert!(names.iter().any(|name| *name == "MediaBlock"));
    let hashed = names.iter().filter(|name| name.starts_with("MediaBlock_"));
    assert_eq!(hashed.filter(|name| name.len() == 19).count(), 1);
}

#[test]
fn new_collections_do_not_rename_the_node_union() {
    let base = || {
        [
            collection(
                "articles",
                [rich("content", [relation(), upload_feature().into()])],
            ),
            Collection::new("media").upload(true),
        ]
    };
    let before = definitions(base());
    let more = [
        Collection::new("pages"),
        Collection::new("documents").upload(true),
    ];
    let after = definitions(base().into_iter().chain(more));
    assert_eq!(unions(&after), unions(&before));
    let texts: String = unions(&after)
        .iter()
        .map(|name| after[*name].to_string())
        .collect();
    assert!(texts.contains("'pages'") && texts.contains("'documents'"));
}

#[test]
fn the_first_collections_do_not_rename_the_node_union() {
    let articles = || {
        let relationship = relationship_feature().disabled_collections(["articles"]);
        collection(
            "articles",
            [rich(
                "content",
                [relationship.into(), upload_feature().into()],
            )],
        )
    };
    let before = definitions([articles()]);
    let after = definitions([
        articles(),
        Collection::new("pages"),
        Collection::new("media").upload(true),
    ]);
    assert_eq!(output_unions(&before).len(), 1);
    assert_eq!(output_unions(&after), output_unions(&before));
}

#[test]
fn editors_with_different_collections_get_their_own_node_union() {
    let pages = relationship_feature().enabled_collections(["pages"]);
    let others = upload_feature().disabled_collections(["media"]);
    let captioned = upload_feature().collection("media", [text("caption").into()]);
    let definitions = definitions([
        collection(
            "articles",
            [
                rich("allRelationships", [relation()]),
                rich("pageRelationships", [pages.into()]),
                rich("allUploads", [upload_feature().into()]),
                rich("otherUploads", [others.into()]),
                rich("captionedUploads", [captioned.into()]),
            ],
        ),
        Collection::new("pages"),
        Collection::new("media").upload(true),
        Collection::new("documents").upload(true),
    ]);
    assert_eq!(output_unions(&definitions).len(), 5);
}

#[test]
fn an_editor_names_its_node_union() {
    let schema = schema([named("content", "ArticleNodes", [relation()])]).unwrap();
    let definitions = &schema["$defs"];
    assert!(definitions["ArticleNodes"].is_object());
    assert!(definitions["ArticleNodesInput"].is_object());
    assert!(unions(definitions).is_empty());
    let text = schema.to_string();
    assert!(text.contains("LexicalRichText<ArticleNodes>"));
    assert!(text.contains("LexicalRichText<ArticleNodesInput>"));
}

#[test]
fn editors_with_the_same_type_share_a_name() {
    let plain = schema([
        named("summary", "PlainNodes", []),
        named("notes", "PlainNodes", []),
    ])
    .unwrap();
    assert!(plain["$defs"]["PlainNodes"].is_object());
    assert!(plain["$defs"]["PlainNodesInput"].is_null());

    let link = || link_feature().into();
    let heading = || heading_feature().into();
    let linked = schema([
        named("summary", "LinkedNodes", [link(), heading()]),
        named("notes", "LinkedNodes", [heading(), link()]),
    ])
    .unwrap();
    assert!(linked["$defs"]["LinkedNodes"].is_object());
    assert!(linked["$defs"]["LinkedNodesInput"].is_null());
}

#[test]
fn a_name_stands_for_one_type() {
    let shapes = message([
        named("summary", "SharedNodes", []),
        named("content", "SharedNodes", [relation()]),
    ]);
    assert!(shapes.contains(r#"interfaceName "SharedNodes" is used for different shapes"#));

    let page = message([named("content", "Page", [])]);
    assert!(
        page.contains(
            r#"interfaceName "Page" is also the interface name of the "pages" collection"#
        )
    );

    let mut drafts = Collection::new("drafts");
    drafts.typescript = Some(Typescript {
        interface: Some("ArticleNodesInput".into()),
    });
    let articles = collection("articles", [named("content", "ArticleNodes", [relation()])]);
    let input = config_schema(&finish([articles, drafts], true), IdType::Text).unwrap_err();
    assert!(input.to_string().contains(
        r#"interfaceName "ArticleNodesInput" is also the interface name of the "drafts" collection"#
    ));

    let select = message([
        group("details")
            .interface_name("Details")
            .field(text("title"))
            .into(),
        named("content", "Details_select", []),
    ]);
    assert!(select.contains(r#"interfaceName "Details_select""#));

    for name in ["articles", "SerializedTextNode"] {
        let text = message([named("content", name, [])]);
        assert!(text.contains(&format!(
            r#"interfaceName "{name}" is also the name of a type or definition"#
        )));
    }

    let unnamed = || rich("related", [relation()]);
    let schema = schema([unnamed()]).unwrap();
    let hashed = output_unions(&schema["$defs"])[0];
    let text = message([named("content", hashed, []), unnamed()]);
    assert!(text.contains(&format!(r#"interfaceName "{hashed}""#)));
}

#[test]
fn names_keep_dollar_signs() {
    let schema = schema([named("content", "Article$$Nodes", [])]).unwrap();
    assert!(schema["$defs"]["Article$$Nodes"].is_object());
    assert!(!schema.to_string().contains("Article$Nodes"));
}

#[test]
fn a_second_name_for_the_same_editor_is_an_alias() {
    let related = schema([
        named("postnodesContent", "PostNodes", [relation()]),
        named("pagenodesContent", "PageNodes", [relation()]),
    ])
    .unwrap();
    let definitions = &related["$defs"];
    assert!(definitions["PostNodes"]["oneOf"].is_array());
    assert_eq!(definitions["PageNodes"], alias("PostNodes"));
    assert_eq!(definitions["PageNodesInput"], alias("PostNodesInput"));
    assert!(related.to_string().contains("LexicalRichText<PageNodes>"));

    let plain = schema([
        named("postnodesContent", "PostNodes", []),
        named("pagenodesContent", "PageNodes", []),
    ])
    .unwrap();
    assert_eq!(plain["$defs"]["PageNodes"], alias("PostNodes"));
    assert!(plain["$defs"]["PageNodesInput"].is_null());
}

#[test]
fn different_editors_with_names_keep_their_types() {
    let headings = schema([
        named("postnodesContent", "PostNodes", []),
        named("pagenodesContent", "PageNodes", [heading_feature().into()]),
    ]);
    let links = schema([
        named("postnodesContent", "PostNodes", [link_with("rel")]),
        named("pagenodesContent", "PageNodes", [link_with("target")]),
    ]);
    for schema in [headings.unwrap(), links.unwrap()] {
        assert!(schema["$defs"]["PageNodes"]["oneOf"].is_array());
    }
}

#[test]
fn an_alias_is_a_typescript_type() {
    let fields = [
        named("postnodesContent", "PostNodes", []),
        named("pagenodesContent", "PageNodes", []),
    ];
    let config = finish([collection("articles", fields)], false);
    let types = generate_types(&config, IdType::Text).unwrap();
    assert!(types.contains("export type PageNodes = PostNodes"));
    assert_eq!(types.matches("export type PostNodes =").count(), 1);
}

#[test]
fn an_input_schema_holds_an_editor_with_two_names_once() {
    let heading = || [heading_feature().into()];
    let fields = [
        named("postnodesContent", "PostNodes", heading()),
        named("pagenodesContent", "PageNodes", heading()),
    ];
    let config = finish([collection("articles", fields)], false);
    let articles = EntityConfig::Collection(config.collections[0].clone());
    let schema = input_schema(&config, IdType::Text, &articles, SchemaPurpose::Discovery);
    let schema = schema.unwrap();
    let definitions = schema["$defs"].as_object().unwrap().values();
    let with_heading = definitions.filter(|schema| schema.to_string().contains(r#""heading""#));
    assert_eq!(with_heading.count(), 1);
}

#[test]
fn schemas_of_many_named_editors_are_quick() {
    let without_link = || {
        let mut features = default_features();
        features.retain(|feature| feature.key() != "link");
        features
    };
    let editors = [
        ("body", lexical().interface_name("BodyNodes")),
        ("article", lexical().interface_name("ArticleNodes")),
        (
            "note",
            lexical()
                .features(without_link())
                .interface_name("NoteNodes"),
        ),
    ];
    let fields = editors.into_iter().flat_map(|(prefix, editor)| {
        (0..100).map(move |index| {
            rich_text(format!("{prefix}{index}"))
                .editor(editor.clone())
                .into()
        })
    });
    let started = Instant::now();
    let schema = schema(fields).unwrap();
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(schema["$defs"]["ArticleNodes"], alias("BodyNodes"));
    assert!(schema["$defs"]["NoteNodes"]["oneOf"].is_array());
}
