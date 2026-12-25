use cargohold::{Block, Collection, Config, TypescriptConfig, blocks, rich_text, text};

fn blocks_collection() -> Collection {
    Collection::new("blocks-collection")
        .field(blocks("layout").block(content()))
        .versions(false)
}

fn content() -> Block {
    Block::new("content")
        .field(rich_text("richText"))
        .field(text("field1"))
        .field(text("field2"))
        .field(text("field3"))
        .field(text("field4"))
        .field(text("field5"))
        .field(text("field6"))
        .field(text("field7"))
        .field(text("field8"))
        .field(text("field9"))
}

pub fn config(config: Config) -> Config {
    config
        .collection(blocks_collection())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
