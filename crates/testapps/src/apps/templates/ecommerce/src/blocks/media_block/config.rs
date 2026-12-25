use cargohold::{Block, upload};

pub fn media_block() -> Block {
    Block::new("mediaBlock")
        .interface_name("MediaBlock")
        .field(upload("media", "media").required())
}
