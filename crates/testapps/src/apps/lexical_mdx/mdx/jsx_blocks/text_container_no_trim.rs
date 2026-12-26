use cargohold::{Block, text};

use super::text_jsx;

pub fn text_container_no_trim_block() -> Block {
    Block::new("TextContainerNoTrim")
        .field(text("text"))
        .jsx(text_jsx("text").do_not_trim_children(true))
}
