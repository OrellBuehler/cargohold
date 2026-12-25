use cargohold::{Block, text};

// Not ported yet: jsx, lexical-mdx/mdx/jsxBlocks/TextContainer.ts:5
pub fn text_container_block() -> Block {
    Block::new("TextContainer").field(text("text"))
}
