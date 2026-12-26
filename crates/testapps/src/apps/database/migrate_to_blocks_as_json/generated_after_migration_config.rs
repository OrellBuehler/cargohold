use std::env;

use cargohold::{
    Block, Collection, CollectionVersions, Config, Global, GlobalVersions, Localization, blocks,
    js::Js, postgres, relationship, select, text,
};

fn relation() -> Collection {
    Collection::new("relation")
        .field(text("name"))
        .versions(false)
}

fn posts_versioned() -> Collection {
    Collection::new("posts-versioned")
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title"))
        .field(blocks("content").block(text_block()))
}

fn text_block() -> Block {
    Block::new("textBlock")
        .field(text("text"))
        .field(relationship("relation", "relation"))
        .field(relationship("manyRelations", "relation").has_many(true))
}

fn posts_batches() -> Collection {
    Collection::new("posts-batches")
        .field(text("title"))
        .field(blocks("content").block(text_block_block()))
        .versions(false)
}

fn text_block_block() -> Block {
    Block::new("textBlock").field(text("text"))
}

fn posts() -> Collection {
    Collection::new("posts")
        .field(text("title"))
        .field(
            blocks("content")
                .block(text_block_block_2())
                .block(block_second())
                .block(block_third()),
        )
        .field(
            blocks("localizedContent")
                .localized()
                .block(text_block_localized()),
        )
        .versions(false)
}

fn text_block_block_2() -> Block {
    Block::new("textBlock")
        .field(text("text"))
        .field(select(
            "select",
            [("option1", "Option 1"), ("option2", "Option 2")],
        ))
        .field(relationship("relation", "relation"))
        .field(relationship("manyRelations", "relation").has_many(true))
}

fn block_second() -> Block {
    Block::new("block_second").field(text("text"))
}

fn block_third() -> Block {
    Block::new("block_third").field(text("text"))
}

fn text_block_localized() -> Block {
    Block::new("textBlockLocalized").field(text("text"))
}

fn global_versioned() -> Global {
    Global::new("global-versioned")
        .versions(GlobalVersions::new().drafts(true))
        .field(blocks("content").block(text_block_block()))
}

fn global() -> Global {
    Global::new("global")
        .field(blocks("content").block(text_block_block()))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .secret("__")
        .db(postgres(
            env::var("POSTGRES_URL")
                .ok()
                .truthy_or(env::var("DATABASE_URL").ok())
                .truthy_or("postgres://payload:payload@localhost:5433/payload")
                .to_text(),
        ))
        .localization(Localization::new(vec!["en".into(), "fr".into()], "en"))
        .collection(relation())
        .collection(posts_versioned())
        .collection(posts_batches())
        .collection(posts())
        .global(global_versioned())
        .global(global())
}
