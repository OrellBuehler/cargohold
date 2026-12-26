use cargohold::{Block, code};

use super::text_jsx;

pub fn inline_code_block() -> Block {
    Block::new("InlineCode")
        .field(code("code"))
        .jsx(text_jsx("code"))
}
