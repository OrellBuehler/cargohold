use cargohold::{
    Block, BlockAdmin, BlockRef, Cms, Collection, CollectionAdmin, Component, Config, Document,
    Editor, Field, FieldKind, I18nOptions, Memory, Value, json, languages, relationship, rich_text,
    row, start, text,
};
use cargohold_richtext::{
    DisableAutoLinks, Feature, Lexical, align_feature, blockquote_feature, blocks_feature,
    default_features, fixed_toolbar_feature, heading_feature, indent_feature, lexical,
    lexical_admin, link_feature, relationship_feature, table_feature, text_state_feature,
    upload_feature,
};
use serde_json::from_str;

fn run<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Runtime::new().unwrap().block_on(future)
}

fn more(feature: impl Into<Feature>) -> Lexical {
    let mut features = default_features();
    features.push(feature.into());
    lexical().features(features)
}

fn editors() -> Vec<(&'static str, Lexical)> {
    let banner = Block::new("banner")
        .admin(BlockAdmin::new().components([
            ("Block".to_string(), Component::from("/Banner#Banner")),
            ("Label".to_string(), Component::from("/Banner#Label")),
        ]))
        .field(text("title"))
        .field(rich_text("inside").editor(lexical().feature(heading_feature())));
    let mention = Block::new("mention").field(relationship("person", "posts"));
    let blocks = blocks_feature()
        .block(banner)
        .block("shared")
        .inline_block(mention);
    let color = json!({ "color": { "red": { "css": { "color": "red" }, "label": "Red" } } });
    let editor = |feature: Feature| lexical().feature(feature);
    vec![
        ("empty", lexical().features([])),
        ("blocks", more(blocks)),
        ("noBlocks", editor(blocks_feature().into())),
        (
            "link",
            lexical()
                .feature(
                    link_feature()
                        .disable_auto_links(DisableAutoLinks::CreationOnly)
                        .enabled_collections(["posts"]),
                )
                .feature(align_feature()),
        ),
        (
            "ownLink",
            lexical().feature(
                link_feature()
                    .disabled_collections(["posts"])
                    .fields(|_| vec![text("rel").into(), text("url").default_value("/").into()]),
            ),
        ),
        (
            "upload",
            lexical().feature(upload_feature().collection("media", [text("caption").into()])),
        ),
        (
            "uploads",
            lexical().feature(
                upload_feature()
                    .collection("media", [])
                    .disabled_collections(["media"]),
            ),
        ),
        (
            "relation",
            lexical()
                .feature(relationship_feature().disabled_collections(["posts"]))
                .feature(blockquote_feature()),
        ),
        (
            "sizes",
            lexical()
                .feature(heading_feature().enabled_heading_sizes(["h3", "h1"]))
                .feature(
                    indent_feature()
                        .disabled_nodes(["quote"])
                        .disable_tab_node(true),
                ),
        ),
        (
            "table",
            lexical()
                .feature(table_feature())
                .feature(fixed_toolbar_feature().apply_to_focused_editor(true))
                .feature(text_state_feature().state(color)),
        ),
        (
            "admin",
            lexical()
                .admin(lexical_admin().hide_gutter(true).placeholder("Write"))
                .config(json!({ "namespace": "own" }))
                .views("/views#views"),
        ),
    ]
}

async fn setup() -> Cms {
    let shared = Block::new("shared")
        .field(text("name"))
        .field(row().field(text("inRow")));
    let mut posts = Collection::new("posts").field(rich_text("plain"));
    for (name, editor) in editors() {
        posts = posts.field(rich_text(name).editor(editor));
    }
    let supported_languages = [
        languages::en(),
        languages::de(),
        languages::zh(),
        languages::my(),
    ];
    let config = Config::new("secret", Memory)
        .i18n(I18nOptions {
            supported_languages: supported_languages.into_iter().collect(),
            ..I18nOptions::default()
        })
        .editor(lexical())
        .block(shared)
        .collection(Collection::new("media").upload(true).field(text("alt")))
        .collection(
            Collection::new("hidden").admin(
                CollectionAdmin::new()
                    .enable_rich_text_link(false)
                    .enable_rich_text_relationship(false),
            ),
        )
        .collection(posts);
    start(config).await.unwrap()
}

fn shape(field: &Field) -> Value {
    let whole = json!(field);
    let fields = field.fields();
    let blocks = match &field.kind {
        FieldKind::Blocks(kind) => Some(kind.blocks.iter().map(|block| match block {
            BlockRef::Block(block) => json!([block.slug, shapes(&block.fields)]),
            BlockRef::Slug(slug) => json!(slug),
        })),
        _ => None,
    };
    json!([
        whole["type"],
        field.name(),
        whole["admin"]["components"],
        (!fields.is_empty()).then(|| shapes(fields)),
        blocks.map(Iterator::collect::<Value>),
    ])
}

fn shapes(fields: &[Field]) -> Value {
    fields.iter().map(shape).collect()
}

fn described(editor: &Editor, name: &str, cms: &Cms) -> Value {
    let panel = editor.panel().unwrap();
    let features = panel.features.iter().map(|feature| {
        without_nulls(json!({
            "key": feature.key,
            "client": feature.client,
            "props": feature.client_props,
            "schemas": feature.schemas,
        }))
    });
    let fields = editor.sub_fields(&cms.config).into_iter();
    without_nulls(json!({
        "name": name,
        "config": panel.config,
        "views": panel.views,
        "features": features.collect::<Value>(),
        "fields": fields.map(|(name, fields)| json!([name, shapes(&fields)])).collect::<Value>(),
    }))
}

fn without_nulls(mut value: Value) -> Value {
    if let Value::Object(entries) = &mut value {
        entries.retain(|_, value| !value.is_null());
    }
    value
}

#[test]
fn describes_editors_for_the_panel() {
    let cms = run(setup());
    let posts = cms.collection("posts").unwrap();
    for line in include_str!("payload/panel.jsonl").lines() {
        let expected: Document = from_str(line).unwrap();
        if let Some(texts) = expected.get("translations") {
            for (language, texts) in texts.as_object().unwrap() {
                let own = &cms.config.i18n.translations[language]["lexical"];
                assert_eq!(own, texts, "texts in {language}");
            }
            continue;
        }
        let name = expected["name"].as_str().unwrap();
        let field = posts.fields.iter().find(|field| field.name() == Some(name));
        let FieldKind::RichText(kind) = &field.unwrap().kind else {
            panic!("{name} is no rich text");
        };
        let editor = kind.editor.as_ref().unwrap();
        let mut expected = Value::from(expected.clone());
        let admin = expected.as_object_mut().unwrap().shift_remove("admin");
        assert_eq!(described(editor, name, &cms), expected);
        let own = editor.panel().unwrap().admin;
        let Some(admin) = admin else {
            assert!(!own.hide_gutter && own.placeholder.is_none());
            continue;
        };
        assert_eq!(admin["hideGutter"], own.hide_gutter);
        assert_eq!(admin["hideAddBlockButton"], own.hide_add_block_button);
        assert_eq!(admin["placeholder"], json!(own.placeholder));
    }
}
