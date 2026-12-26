use cargohold::{Block, text};

use super::text_jsx;

pub fn text_container_block() -> Block {
    Block::new("TextContainer")
        .field(text("text"))
        .jsx(text_jsx("text"))
}
