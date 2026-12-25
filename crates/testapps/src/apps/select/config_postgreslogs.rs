use std::env;

use cargohold::{
    Block, Collection, Config, Global, Localization, TypescriptConfig, Upload, blocks, number,
    postgres, relationship, text, upload,
};

use crate::apps::select::{
    collections::{
        custom_id, deep_posts, force_select, localized_posts, pages, points, posts, users,
        versioned_posts,
    },
    get_config,
};

fn upload_collection() -> Collection {
    Collection::new("upload")
        .field(relationship("link", "rels"))
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}

fn rels() -> Collection {
    Collection::new("rels").field(text("text")).versions(false)
}

fn block() -> Block {
    Block::new("block")
        .field(relationship("hasMany", "rels").has_many(true))
        .field(relationship("hasOne", "rels"))
}

fn relationships_blocks() -> Collection {
    Collection::new("relationships-blocks")
        .field(blocks("blocks").block(block()))
        .versions(false)
}

fn select_relationship_block() -> Block {
    Block::new("select-relationship-block")
        .field(relationship("link", "rels"))
        .interface_name("SelectRelationshipBlock")
}

fn select_documents() -> Collection {
    Collection::new("select-documents")
        .field(blocks("blocks").block(select_relationship_block()))
        .field(upload("upload", "upload"))
        .versions(false)
}

fn global_post() -> Global {
    Global::new("global-post")
        .field(text("text"))
        .field(number("number"))
        .versions(false)
}

fn force_select_global() -> Global {
    Global::new("force-select-global")
        .field(text("text"))
        .field(text("field1"))
        .field(text("field2"))
        .select(get_config::force_select_global_select)
        .versions(false)
}

// Not ported yet: editor (lexicalEditor), select/config.postgreslogs.ts:19
// Not ported yet: db.logger, select/config.postgreslogs.ts:14
pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(localized_posts::localized_posts_collection())
        .collection(versioned_posts::versioned_posts_collection())
        .collection(deep_posts::deep_posts_collection())
        .collection(pages::pages())
        .collection(points::points())
        .collection(force_select::force_select())
        .collection(upload_collection())
        .collection(rels())
        .collection(relationships_blocks())
        .collection(select_documents())
        .collection(custom_id::custom_id())
        .collection(users::users_collection())
        .cors(["http://localhost:3000", "http://localhost:3001"])
        .global(global_post())
        .global(force_select_global())
        .localization(Localization::new(vec!["en".into(), "de".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .db(postgres(
            env::var("POSTGRES_URL")
                .or_else(|_| env::var("DATABASE_URL"))
                .unwrap_or_else(|_| "postgres://payload:payload@localhost:5433/payload".into()),
        ))
}
