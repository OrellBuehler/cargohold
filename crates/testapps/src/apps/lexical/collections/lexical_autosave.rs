use cargohold::{
    Block, Collection, CollectionVersions, Drafts, Error, FieldHookArgs, FieldHookOutput, Result,
    array, blocks, relationship, rich_text,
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
    Block::new("textBlock").field(text("blockTitle").after_change(block_title_after_change))
}

// Not ported yet: lexical/collections/LexicalAutosave/index.ts:48
//
// ({ value, previousValue, operation }) => {
//   autosaveHookLog.relationshipField = {
//     operation,
//     previousValue,
//     value,
//   }
// }
fn block_title_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "lexical/collections/LexicalAutosave/index.ts:48",
    ))
}

fn link_block() -> Block {
    Block::new("linkBlock").field(
        relationship("relationshipInLink", "text-fields")
            .after_change(relationship_in_link_after_change),
    )
}

// Not ported yet: lexical/collections/LexicalAutosave/index.ts:77
//
// ({ value, previousValue, operation }) => {
//   autosaveHookLog.relationshipField = {
//     operation,
//     previousValue,
//     value,
//   }
// }
fn relationship_in_link_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "lexical/collections/LexicalAutosave/index.ts:77",
    ))
}
