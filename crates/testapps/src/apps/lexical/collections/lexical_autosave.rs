use cargohold::{
    Block, Collection, CollectionVersions, Drafts, FieldHookArgs, array, blocks, relationship,
    rich_text,
    richtext::{blocks_feature, lexical, link_feature},
    text,
};

pub fn lexical_autosave() -> Collection {
    Collection::new("lexical-autosave")
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
        .field(text("title"))
        .field(array("cta").field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    blocks_feature().block(text_block()).into(),
                    link_feature()
                        .fields(|_| vec![blocks("linkBlocks").block(link_block()).into()])
                        .into(),
                ]);
                features
            })),
        ))
}

fn text_block() -> Block {
    Block::new("textBlock").field(text("blockTitle").after_change(|_: FieldHookArgs| ()))
}

fn link_block() -> Block {
    Block::new("linkBlock").field(
        relationship("relationshipInLink", "text-fields").after_change(|_: FieldHookArgs| ()),
    )
}
