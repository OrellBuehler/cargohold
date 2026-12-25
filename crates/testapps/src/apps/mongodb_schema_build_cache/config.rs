use cargohold::{
    Block, Collection, CollectionVersions, Config, Localization, TypescriptConfig, blocks, number,
    point, relationship, text,
};

fn leaf_block() -> Block {
    Block::new("cache-leaf")
        .field(text("value").required())
        .field(text("localizedText").localized())
        .field(text("uniqueText").unique())
        .field(point("location"))
        .field(relationship("target", "numeric-targets"))
}

fn left_block() -> Block {
    Block::new("cache-left").field(blocks("leaves").block("cache-leaf"))
}

fn right_block() -> Block {
    Block::new("cache-right").field(blocks("leaves").block("cache-leaf"))
}

fn root_block() -> Block {
    Block::new("cache-root").field(blocks("branches").block("cache-left").block("cache-right"))
}

fn numeric_targets() -> Collection {
    Collection::new("numeric-targets")
        .field(number("id").required())
        .field(text("title").required())
}

fn schema_cache_pages() -> Collection {
    Collection::new("schema-cache-pages")
        .field(text("title").required())
        .field(blocks("layout").block("cache-root"))
        .field(blocks("localizedLayout").block("cache-root").localized())
        .versions(CollectionVersions::new().drafts(true))
}

pub fn config(config: Config) -> Config {
    config
        .block(leaf_block())
        .block(left_block())
        .block(right_block())
        .block(root_block())
        .collection(numeric_targets())
        .collection(schema_cache_pages())
        .localization(Localization::new(vec!["en".into(), "de".into()], "en").fallback(true))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
