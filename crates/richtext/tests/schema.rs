use cargohold::{
    Block, Collection, Config, Field, IdType, Memory, Value, config_schema, rich_text, row, start,
    text,
};
use cargohold_richtext::{
    Feature, blocks_feature, bold_feature, default_features, heading_feature, lexical,
    link_feature, relationship_feature, table_feature, upload_feature,
};
use serde_json::{from_str, to_string};

fn rich(name: &str, features: impl IntoIterator<Item = Feature>) -> Field {
    let editor = lexical().features(features);
    rich_text(name).editor(editor).into()
}

fn named(name: &str, interface_name: &str, features: impl IntoIterator<Item = Feature>) -> Field {
    let editor = lexical().features(features).interface_name(interface_name);
    rich_text(name).editor(editor).into()
}

fn with_defaults(feature: impl Into<Feature>) -> Vec<Feature> {
    let mut features = default_features();
    features.push(feature.into());
    features
}

fn sized() -> Feature {
    heading_feature().enabled_heading_sizes(["h2", "h1"]).into()
}

fn banner() -> Block {
    Block::new("banner")
        .field(text("title").required())
        .field(rich("inside", [bold_feature()]))
}

fn config() -> Config {
    let link = link_feature().fields(|args| {
        let mut fields = args.default_fields;
        fields.push(text("rel").required().into());
        fields.push(row().field(text("inRow")).into());
        fields
    });
    let blocks = blocks_feature()
        .block(banner())
        .block("shared")
        .inline_block(Block::new("mention").field(text("name")));
    let mut hidden = Collection::new("hidden").field(text("name"));
    hidden.admin.enable_rich_text_relationship = false;
    let posts = Collection::new("posts")
        .field(rich_text("plain"))
        .field(rich_text("needed").required())
        .field(rich("same", default_features()))
        .field(rich("small", [bold_feature()]))
        .field(rich("sizes", [sized()]))
        .field(rich(
            "noSizes",
            [heading_feature().enabled_heading_sizes(Vec::new()).into()],
        ))
        .field(rich("table", [table_feature()]))
        .field(rich("link", [link.into()]))
        .field(rich(
            "noAuto",
            [link_feature()
                .disable_auto_links(cargohold_richtext::DisableAutoLinks::Always)
                .into()],
        ))
        .field(rich(
            "relation",
            [relationship_feature().enabled_collections(["posts"]).into()],
        ))
        .field(rich(
            "without",
            [relationship_feature()
                .disabled_collections(["pages", "posts"])
                .into()],
        ))
        .field(rich(
            "upload",
            [upload_feature()
                .collection("media", [text("caption").required().into()])
                .into()],
        ))
        .field(rich(
            "oneUpload",
            [upload_feature().enabled_collections(["files"]).into()],
        ))
        .field(rich("blocks", with_defaults(blocks)))
        .field(rich("oneBlock", [blocks_feature().block(banner()).into()]))
        .field(named("first", "FirstNodes", [sized()]))
        .field(named("second", "SecondNodes", [sized()]))
        .field(named(
            "third",
            "ThirdNodes",
            [relationship_feature().into()],
        ))
        .field(named(
            "fourth",
            "FourthNodes",
            [relationship_feature().into()],
        ));
    let pages = Collection::new("pages")
        .field(rich_text("plain"))
        .field(named("first", "FirstNodes", [sized()]))
        .field(rich("upload", [upload_feature().into()]));
    let mut config = Config::new("secret", Memory)
        .editor(lexical())
        .block(
            Block::new("shared")
                .interface_name("SharedBlock")
                .field(text("name")),
        )
        .collection(Collection::new("media").upload(true).field(text("alt")))
        .collection(Collection::new("files").upload(true).field(text("id")))
        .collection(hidden)
        .collection(posts)
        .collection(pages);
    config.settings.typescript.generate_input_types = true;
    config
}

#[test]
fn types_describe_rich_text_like_in_payload() {
    let cms = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(start(config()))
        .unwrap();
    let (schema, types) = config_schema(&cms.config, IdType::Number).unwrap();
    let definitions = schema["$defs"].as_object().unwrap();
    for line in include_str!("payload/schema.jsonl").lines() {
        let (name, answer): (String, Value) = from_str(line).unwrap();
        let own = match &*name {
            "types" => types.clone().into(),
            _ => definitions.get(&name).cloned().unwrap_or_default(),
        };
        assert!(
            to_string(&own).unwrap() == to_string(&answer).unwrap(),
            "{name}\n  payload: {answer}\n  own:     {own}\n{:?}",
            definitions.keys().collect::<Vec<_>>()
        );
    }
}
