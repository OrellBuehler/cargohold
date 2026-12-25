use cargohold::{Block, array, group, json, text, textarea};

// Not ported yet: jsx, lexical-mdx/mdx/jsxBlocks/restExamples/index.ts:52
pub fn rest_examples_block() -> Block {
    Block::new("restExamples")
        .field(
            array("data")
                .field(text("operation"))
                .field(text("method"))
                .field(text("path"))
                .field(text("description"))
                .field(
                    group("example")
                        .field(text("slug"))
                        .field(json("req"))
                        .field(json("res"))
                        .field(textarea("drawerContent")),
                ),
        )
        .interface_name("RestExamplesBlock")
}
