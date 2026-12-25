use cargohold::{Block, select, upload};

use crate::apps::live_preview::fields::invert_background;

pub fn media_block() -> Block {
    Block::new("mediaBlock")
        .field(invert_background::invert_background())
        .field(
            select(
                "position",
                [("default", "Default"), ("fullscreen", "Fullscreen")],
            )
            .default_value("default"),
        )
        .field(upload("media", "media").required())
}
