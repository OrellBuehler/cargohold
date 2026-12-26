use std::env;

use cargohold::{AdminConfig, Collection, Config, js::Js, postgres, relationship, text};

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
                .ok()
                .truthy_or(env::var("DATABASE_URL").ok())
                .truthy_or("postgres://payload:payload@localhost:5433/payload")
                .to_text(),
        ))
        .secret("uuid-v7-test-secret")
        .collection(posts())
        .collection(categories())
        .collection(articles())
        .admin(AdminConfig::new().auto_login(false))
}
