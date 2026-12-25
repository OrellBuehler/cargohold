use cargohold::{
    Block, Collection, CollectionAdmin, FieldAdmin, FieldHookArgs,
    js::{Js, add},
    json, number, relationship, rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

pub fn lexical_localized_fields() -> Collection {
    Collection::new("lexical-localized-fields")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .list_searchable_fields(["title"]),
        )
        .read_access(|_| true)
        .field(text("title").required().localized())
        .field(
            rich_text("lexicalBlocksSubLocalized")
                .admin(
                    FieldAdmin::new()
                        .description("Non-localized field with localized block subfields"),
                )
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.push(blocks_feature().block(block_lexical_localized()).into());
                    features
                })),
        )
        .field(
            rich_text("lexicalBlocksLocalized")
                .admin(
                    FieldAdmin::new().description("Localized field with localized block subfields"),
                )
                .localized()
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.push(blocks_feature().block(block_lexical_localized2()).into());
                    features
                })),
        )
        .versions(false)
}

fn block_lexical_localized() -> Block {
    Block::new("blockLexicalLocalized")
        .field(text("textLocalized").localized())
        .field(
            number("counter")
                .before_change(|args: FieldHookArgs| {
                    if args.value.is_truthy() {
                        Some(add(&args.value, 1))
                    } else {
                        Some(json!(1))
                    }
                })
                .after_read(|args: FieldHookArgs| {
                    if args.value.is_truthy() {
                        (args.value.to_number() * 10.0).to_json()
                    } else {
                        Some(json!(10))
                    }
                }),
        )
        .field(relationship("rel", "lexical-localized-fields"))
}

fn block_lexical_localized2() -> Block {
    Block::new("blockLexicalLocalized2")
        .field(text("textLocalized").localized())
        .field(relationship("rel", "lexical-localized-fields"))
}
