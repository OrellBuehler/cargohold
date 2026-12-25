use cargohold::{Block, code};

// Not ported yet: jsx, lexical-mdx/mdx/jsxBlocks/inlineCode.ts:5
pub fn inline_code_block() -> Block {
    Block::new("InlineCode").field(code("code"))
}
