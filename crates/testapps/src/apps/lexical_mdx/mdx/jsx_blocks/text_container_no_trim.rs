use cargohold::{Block, text};

// Not ported yet: jsx, lexical-mdx/mdx/jsxBlocks/TextContainerNoTrim.ts:5
pub fn text_container_no_trim_block() -> Block {
    Block::new("TextContainerNoTrim").field(text("text"))
}
