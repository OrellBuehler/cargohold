use cargohold::{
    Block, Collection, Config, TypescriptConfig, array, blocks, group, row, select, tabs, text,
    unnamed_tab,
};

fn collection1() -> Collection {
    Collection::new("collection1")
        .field(row().field(text("testing").required()))
        .field(tabs().tab(unnamed_tab("Tab 1").field(text("title").required())))
        .field(
            array("meta")
                .interface_name("SharedMetaArray")
                .field(text("title"))
                .field(text("description")),
        )
        .field(blocks("blocks").required().block(block1()).block(block2()))
        .versions(false)
}

fn block1() -> Block {
    Block::new("block1")
        .interface_name("SharedMetaBlock")
        .field(text("b1title").required())
        .field(text("b1description"))
}

fn block2() -> Block {
    Block::new("block2")
        .interface_name("AnotherSharedBlock")
        .field(text("b2title").required())
        .field(text("b2description"))
}

fn collection2() -> Collection {
    Collection::new("collection2")
        .field(
            array("metaArray")
                .interface_name("SharedMetaArray")
                .field(text("title"))
                .field(text("description")),
        )
        .field(
            group("metaGroup")
                .interface_name("SharedMeta")
                .field(text("title"))
                .field(text("description")),
        )
        .field(
            group("nestedGroup").field(
                group("meta")
                    .interface_name("SharedMeta")
                    .field(text("title"))
                    .field(text("description")),
            ),
        )
        .field(text("some[text]"))
        .field(
            select(
                "spaceBottom",
                [
                    ("mb-0", "None"),
                    ("mb-8", "Small"),
                    ("mb-16", "Medium"),
                    ("mb-24", "Large"),
                    ("mb-[150px]", "Extra Large"),
                ],
            )
            .default_value("mb-0"),
        )
        .versions(false)
}

fn no_graphql() -> Collection {
    Collection::new("no-graphql")
        .graphql(false)
        .field(text("name"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .typescript(TypescriptConfig::new().output_file("schema.ts"))
        .collection(collection1())
        .collection(collection2())
        .collection(no_graphql())
}
