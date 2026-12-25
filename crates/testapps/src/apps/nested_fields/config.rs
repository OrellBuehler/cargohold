use cargohold::{
    Block, Collection, Config, TypescriptConfig, array, blocks, collapsible, group, row, tab, tabs,
    text, unnamed_tab,
};

fn nested_fields() -> Collection {
    Collection::new("nested-fields")
        .field(
            array("array").field(
                row().field(
                    collapsible("Collapsible").field(
                        group("group").field(
                            tabs().tab(
                                tab("namedTab")
                                    .field(
                                        tabs()
                                            .tab(unnamed_tab("Unnamed Tab").field(
                                                blocks("blocks").block(block_with_fields()),
                                            )),
                                    )
                                    .label("Named Tab"),
                            ),
                        ),
                    ),
                ),
            ),
        )
        .field(
            tabs().label("Tabs").tab(
                tab("tab1")
                    .field(blocks("layout").block(block_1()).block(block_2()))
                    .label("Tab 1"),
            ),
        )
        .field(
            blocks("blocksWithSimilarConfigs")
                .block(block_1())
                .block(block_2()),
        )
        .versions(false)
}

fn block_with_fields() -> Block {
    Block::new("blockWithFields")
        .field(text("text"))
        .field(array("blockArray").field(text("arrayText")))
}

fn block_1() -> Block {
    Block::new("block-1").field(array("items").field(text("title").required()))
}

fn block_2() -> Block {
    Block::new("block-2").field(array("items").field(text("title2").required()))
}

pub fn config(config: Config) -> Config {
    config
        .collection(nested_fields())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
