use cargohold::{Block, code, select};

pub fn code_block() -> Block {
    Block::new("code")
        .interface_name("CodeBlock")
        .field(
            select(
                "language",
                [
                    ("typescript", "Typescript"),
                    ("javascript", "Javascript"),
                    ("css", "CSS"),
                ],
            )
            .default_value("typescript"),
        )
        .field(code("code").without_label().required())
}
