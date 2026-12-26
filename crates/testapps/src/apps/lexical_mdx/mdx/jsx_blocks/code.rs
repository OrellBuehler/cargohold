use cargohold::{
    Block, BlockAdmin, FieldAdmin, FieldComponents, code, richtext::code_converter, select,
};

pub fn code_block() -> Block {
    Block::new("Code")
        .admin(BlockAdmin::new().jsx("./mdx/jsxBlocks/code/converterClient.js#codeConverterClient"))
        .jsx(code_converter())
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
