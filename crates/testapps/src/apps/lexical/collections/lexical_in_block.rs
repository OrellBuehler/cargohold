use cargohold::{Block, Collection, blocks, rich_text};

// Not ported yet: content: editor (lexicalEditor), lexical/collections/LexicalInBlock/index.ts:11
pub fn lexical_in_block() -> Collection {
    Collection::new("LexicalInBlock")
        .field(rich_text("content"))
        .field(blocks("blocks").block(lexical_in_block2()))
        .versions(false)
}

// Not ported yet: lexical: editor (lexicalEditor), lexical/collections/LexicalInBlock/index.ts:45
fn lexical_in_block2() -> Block {
    Block::new("lexicalInBlock2").field(rich_text("lexical"))
}
