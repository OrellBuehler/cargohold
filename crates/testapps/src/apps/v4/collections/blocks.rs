use cargohold::{Block, blocks, checkbox, email, text, textarea};

pub fn test_block() -> Block {
    Block::new("test-block").field(text("text").required())
}

pub fn hero_block() -> Block {
    Block::new("hero-block")
        .field(text("heading").required())
        .field(text("subheading"))
}

pub fn call_to_action_block() -> Block {
    Block::new("call-to-action-block")
        .field(text("label").required())
        .field(text("url"))
}

pub fn image_block() -> Block {
    Block::new("image-block").field(text("caption"))
}

pub fn quote_block() -> Block {
    Block::new("quote-block")
        .field(textarea("quote").required())
        .field(text("author"))
}

pub fn content_block() -> Block {
    Block::new("content-block")
        .field(text("heading"))
        .field(textarea("body"))
        .field(text("link"))
        .field(text("footnote"))
}

pub fn form_block() -> Block {
    Block::new("form-block")
        .field(text("title"))
        .field(text("firstName"))
        .field(text("lastName"))
        .field(email("email"))
        .field(textarea("message"))
        .field(checkbox("terms"))
}

pub fn test_block_required() -> Block {
    Block::new("test-block-required").field(text("text").required())
}

fn inner_block() -> Block {
    Block::new("inner-block").field(text("innerText"))
}

pub fn outer_block() -> Block {
    Block::new("outer-block").field(text("outerText")).field(
        blocks("nestedBlocks")
            .block(inner_block())
            .block(test_block()),
    )
}
