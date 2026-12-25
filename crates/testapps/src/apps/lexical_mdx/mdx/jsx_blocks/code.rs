use cargohold::{Block, BlockAdmin, FieldAdmin, FieldComponents, code, select};

// Not ported yet: jsx, lexical-mdx/mdx/jsxBlocks/code/code.ts:11
pub fn code_block() -> Block {
    Block::new("Code")
        .admin(BlockAdmin::new().jsx("./mdx/jsxBlocks/code/converterClient.js#codeConverterClient"))
        .field(
            select(
                "language",
                [
                    ("ts", "TypeScript"),
                    ("plaintext", "Plain Text"),
                    ("tsx", "TSX"),
                    ("js", "JavaScript"),
                    ("jsx", "JSX"),
                ],
            )
            .default_value("ts"),
        )
        .field(
            code("code").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("./collections/Posts/CodeFields.js#Code".into()),
                ..FieldComponents::default()
            })),
        )
}
