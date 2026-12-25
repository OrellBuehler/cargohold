use cargohold::{Block, array, radio, select, text, textarea, upload};

pub fn hero_block() -> Block {
    Block::new("talk-hero")
        .field(text("eyebrow"))
        .field(text("heading").required())
        .field(textarea("subheading"))
}

pub fn quote_block() -> Block {
    Block::new("talk-quote")
        .field(textarea("quote").required())
        .field(text("attribution"))
        .field(text("role"))
}

pub fn cta_block() -> Block {
    Block::new("talk-cta")
        .field(text("label").required())
        .field(text("url").required())
        .field(select("style", ["primary", "secondary", "ghost"]).default_value("primary"))
}

pub fn image_with_caption_block() -> Block {
    Block::new("talk-image")
        .field(upload("image", "uploads").required())
        .field(text("caption"))
        .field(radio("align", ["left", "center", "right"]).default_value("center"))
}

pub fn qa_block() -> Block {
    Block::new("talk-qa")
        .field(text("heading").default_value("Q&A"))
        .field(
            array("items")
                .field(text("question").required())
                .field(textarea("answer").required())
                .min_rows(1),
        )
}
