use cargohold::{Block, Collection, CollectionAdmin, blocks, rich_text, text};

pub fn nested_block() -> Block {
    Block::new("nestedBlock").field(text("text"))
}

pub fn block_with_block_ref() -> Block {
    Block::new("blockWithBlockRef").field(blocks("nestedBlocks").block("nestedBlock"))
}

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/LexicalNestedBlocks/index.ts:45
pub fn lexical_nested_blocks() -> Collection {
    Collection::new("lexical-nested-blocks")
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(rich_text("richText"))
        .versions(false)
}
