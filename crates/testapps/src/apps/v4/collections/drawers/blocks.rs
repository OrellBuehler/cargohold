use cargohold::{Block, BlockRef, Labels, code, text, textarea};

fn cta_block() -> Block {
    Block::new("cta-block")
        .labels(Labels::new("CTA Block", "CTA Blocks"))
        .field(text("label").required())
        .field(text("url"))
}

fn hero_block() -> Block {
    Block::new("hero-block")
        .labels(Labels::new("Hero Section", "Hero Sections"))
        .field(text("heading").required())
        .field(text("subheading"))
}

fn media_block() -> Block {
    Block::new("media-block")
        .labels(Labels::new("Media Block", "Media Blocks"))
        .field(text("caption"))
}

fn quote_block() -> Block {
    Block::new("quote-block")
        .labels(Labels::new("Quote", "Quotes"))
        .field(textarea("quote").required())
        .field(text("author"))
}

fn content_block() -> Block {
    Block::new("content-block")
        .labels(Labels::new("Content Block", "Content Blocks"))
        .field(text("heading"))
        .field(textarea("body"))
}

fn gallery_block() -> Block {
    Block::new("gallery-block")
        .labels(Labels::new("Gallery", "Galleries"))
        .field(text("title"))
}

fn accordion_block() -> Block {
    Block::new("accordion-block")
        .labels(Labels::new("Accordion", "Accordions"))
        .field(text("heading").required())
        .field(textarea("content"))
}

fn video_block() -> Block {
    Block::new("video-block")
        .labels(Labels::new("Video Embed", "Video Embeds"))
        .field(text("url").required())
}

fn code_block() -> Block {
    Block::new("code-block")
        .labels(Labels::new("Code Snippet", "Code Snippets"))
        .field(text("language"))
        .field(code("code"))
}

fn table_block() -> Block {
    Block::new("table-block")
        .labels(Labels::new("Table", "Tables"))
        .field(text("caption"))
}

pub fn drawer_blocks() -> Vec<BlockRef> {
    vec![
        cta_block().into(),
        hero_block().into(),
        media_block().into(),
        quote_block().into(),
        content_block().into(),
        gallery_block().into(),
        accordion_block().into(),
        video_block().into(),
        code_block().into(),
        table_block().into(),
    ]
}
