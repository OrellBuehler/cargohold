use cargohold::{
    Block, Collection, CollectionAdmin, blocks, rich_text,
    richtext::{lexical, link_feature},
    text,
};

pub fn lexical_access_control() -> Collection {
    Collection::new("lexical-access-control")
        .read_access(|_| true)
        .create_access(|_| false)
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.push(
                    link_feature()
                        .fields(|args| {
                            let mut fields = args.default_fields;
                            fields.push(blocks("blocks").block(block()).into());
                            fields
                        })
                        .into(),
                );
                features
            })),
        )
        .versions(false)
}

fn block() -> Block {
    Block::new("block").field(text("text"))
}
