use cargohold::{Block, text};

pub fn content_block() -> Block {
    Block::new("content").field(text("text"))
}
