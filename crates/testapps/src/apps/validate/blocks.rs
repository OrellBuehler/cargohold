use cargohold::{Block, text};

pub fn default_draft_validation_block() -> Block {
    Block::new("default-draft-validation-block").field(text("title").localized().required())
}
