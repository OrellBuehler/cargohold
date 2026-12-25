use cargohold::{
    Block, Collection, CollectionAdmin, CollectionVersions, array, blocks, checkbox, code, date,
    email, group, json, number, radio, relationship, select, tab, tabs, text, textarea,
    unnamed_tab,
};

pub fn all_fields_localized() -> Collection {
    Collection::new("all-fields-localized")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text").localized())
        .field(textarea("textarea").localized())
        .field(number("number").localized())
        .field(email("email").localized())
        .field(code("code").localized())
        .field(json("json").localized())
        .field(select("select", ["option1", "option2", "option3"]).localized())
        .field(radio("radio", ["radio1", "radio2"]).localized())
        .field(checkbox("checkbox").localized())
        .field(date("date").localized())
        .field(
            group("localizedGroup")
                .field(text("title").localized())
                .field(textarea("description").localized())
                .localized(),
        )
        .field(
            group("nonLocalizedGroup")
                .field(
                    text("localizedText")
                        .localized()
                        .max_length(20)
                        .min_length(5),
                )
                .field(text("nonLocalizedText")),
        )
        .field(
            array("localizedArray")
                .field(text("item").localized())
                .localized(),
        )
        .field(
            array("nonLocalizedArray").field(
                text("localizedItem")
                    .localized()
                    .max_length(20)
                    .min_length(5),
            ),
        )
        .field(
            blocks("localizedBlocks")
                .block(localized_text_block())
                .block(nested_block())
                .localized(),
        )
        .field(
            tabs()
                .tab(
                    tab("localizedTab")
                        .field(text("tabText").localized())
                        .label("Localized Tab")
                        .localized(),
                )
                .tab(
                    tab("nonLocalizedTab")
                        .field(text("localizedInNonLocalizedTab").localized())
                        .label("Non-Localized Tab"),
                ),
        )
        .field(
            tabs()
                .tab(unnamed_tab("Unnamed Tab").field(text("unnamedTabLocalizedText").localized())),
        )
        .field(
            tabs().tab(
                tab("t1").label("Deeply Nested Tab").localized().field(
                    tabs().tab(
                        tab("t2")
                            .label("Nested Tab Level 2")
                            .field(text("text").localized()),
                    ),
                ),
            ),
        )
        .field(
            group("g1")
                .label("Deeply Nested Group")
                .field(group("g2").field(array("g2a1").field(text("text").localized()).localized()))
                .localized(),
        )
        .field(relationship("selfRelation", "all-fields-localized"))
        .versions(CollectionVersions::new().drafts(true))
}

fn localized_text_block() -> Block {
    Block::new("localizedTextBlock").field(text("text").localized())
}

fn nested_block() -> Block {
    Block::new("nestedBlock").field(array("nestedArray").field(text("item")).localized())
}
