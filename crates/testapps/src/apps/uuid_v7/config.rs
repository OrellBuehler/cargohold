use std::env;

use cargohold::{AdminConfig, Collection, Config, postgres, relationship, text};

fn posts() -> Collection {
    Collection::new("posts")
        .field(text("title"))
        .versions(false)
}

fn categories() -> Collection {
    Collection::new("categories")
        .field(text("name"))
        .versions(false)
}

fn articles() -> Collection {
    Collection::new("articles")
        .field(text("title"))
        .field(relationship("category", "categories"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .db(postgres(
            env::var("POSTGRES_URL")
                .or_else(|_| env::var("DATABASE_URL"))
                .unwrap_or_else(|_| "postgres://payload:payload@localhost:5433/payload".into()),
        ))
        .secret("uuid-v7-test-secret")
        .collection(posts())
        .collection(categories())
        .collection(articles())
        .admin(AdminConfig::new().auto_login(false))
}
