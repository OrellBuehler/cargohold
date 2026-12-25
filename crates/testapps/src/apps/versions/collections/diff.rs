use cargohold::{
    Block, Collection, CollectionVersions, FieldAdmin, FieldComponents, array, blocks, checkbox,
    code, collapsible, date, email, group, json, number, point, radio, relationship, rich_text,
    richtext::{lexical, paragraph_feature, relationship_feature},
    row, select, tab, tabs, text, textarea, unnamed_group, unnamed_tab, upload,
};

pub fn diff() -> Collection {
    Collection::new("diff")
        .field(array("array").field(text("textInArray")))
        .field(
            array("arrayLocalized")
                .localized()
                .field(text("textInArrayLocalized")),
        )
        .field(
            blocks("blocks")
                .block(single_relationship_block())
                .block(many_relationship_block())
                .block(text_block())
                .block(collapsible_block())
                .block(tabs_block()),
        )
        .field(checkbox("checkbox"))
        .field(code("code"))
        .field(collapsible("Collapsible").field(text("textInCollapsible")))
        .field(date("date"))
        .field(email("email"))
        .field(group("group").field(text("textInGroup")))
        .field(unnamed_group().field(text("textInUnnamedGroup")))
        .field(
            unnamed_group()
                .label("Unnamed Labeled Group")
                .field(text("textInUnnamedLabeledGroup")),
        )
        .field(number("number"))
        .field(point("point"))
        .field(json("json"))
        .field(radio(
            "radio",
            [("option1", "Option 1"), ("option2", "Option 2")],
        ))
        .field(relationship("relationship", "draft-posts"))
        .field(relationship("relationshipHasMany", "draft-posts").has_many(true))
        .field(relationship(
            "relationshipPolymorphic",
            ["draft-posts", "text"],
        ))
        .field(
            relationship("relationshipHasManyPolymorphic", ["draft-posts", "text"]).has_many(true),
        )
        .field(
            relationship("relationshipHasManyPolymorphic2", ["draft-posts", "text"]).has_many(true),
        )
        .field(relationship("zeroDepthRelationship", "users").max_depth(0))
        .field(relationship("constrainedRelationship", "text").max_depth(0))
        .field(rich_text("richtext"))
        .field(
            rich_text("richtextWithConstrainedRelationship").editor(
                lexical()
                    .feature(paragraph_feature())
                    .feature(relationship_feature().max_depth(0)),
            ),
        )
        .field(
            rich_text("richtextWithCustomDiff").admin(FieldAdmin::new().components(
                FieldComponents {
                    diff: Some(
                        "./elements/RichTextDiffComponent/index.js#RichTextDiffComponent".into(),
                    ),
                    ..FieldComponents::default()
                },
            )),
        )
        .field(row().field(text("textInRow")))
        .field(text("textCannotRead").read_access(|_| false))
        .field(select(
            "select",
            [("option1", "Option 1"), ("option2", "Option 2")],
        ))
        .field(
            tabs()
                .tab(
                    tab("namedTab1")
                        .field(text("textInNamedTab1"))
                        .field(text("textInNamedTab1ReadFalse").read_access(|_| false))
                        .field(text("textInNamedTab1UpdateFalse").update_access(|_| false)),
                )
                .tab(
                    unnamed_tab("Unnamed Tab 2")
                        .field(text("textInUnnamedTab2"))
                        .field(row().field(text("textInRowInUnnamedTab")).field(
                            text("textInRowInUnnamedTabUpdateFalse").update_access(|_| false),
                        )),
                ),
        )
        .field(text("text"))
        .field(textarea("textArea"))
        .field(upload("upload", "media"))
        .field(upload("uploadHasMany", "media").has_many(true))
        .versions(CollectionVersions::new().drafts(true).max_per_doc(35))
}

fn single_relationship_block() -> Block {
    Block::new("SingleRelationshipBlock")
        .field(text("title"))
        .field(relationship("relatedItem", ["text"]))
}

fn many_relationship_block() -> Block {
    Block::new("ManyRelationshipBlock")
        .field(text("title"))
        .field(relationship("relatedItem", ["text"]).has_many(true))
}

fn text_block() -> Block {
    Block::new("TextBlock").field(text("textInBlock"))
}

fn collapsible_block() -> Block {
    Block::new("CollapsibleBlock").field(
        collapsible("Collapsible")
            .field(
                collapsible("Nested Collapsible")
                    .field(text("textInCollapsibleInCollapsibleBlock")),
            )
            .field(row().field(text("textInRowInCollapsibleBlock"))),
    )
}

fn tabs_block() -> Block {
    Block::new("TabsBlock").field(
        tabs()
            .tab(tab("namedTab1InBlock").field(text("textInNamedTab1InBlock")))
            .tab(
                unnamed_tab("Unnamed Tab 2 In Block")
                    .field(text("textInUnnamedTab2InBlock"))
                    .field(text("textInUnnamedTab2InBlockAccessFalse").read_access(|_| false))
                    .field(row().field(text("textInRowInUnnamedTab2InBlock"))),
            ),
    )
}
