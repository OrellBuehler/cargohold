use cargohold::{AdminConfig, Collection, Config, relationship, text};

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

// Not ported yet: db (postgresAdapter), uuid-v7/config.ts:18
pub fn config(config: Config) -> Config {
    config
        .secret("uuid-v7-test-secret")
        .collection(posts())
        .collection(categories())
        .collection(articles())
        .admin(AdminConfig::new().auto_login(false))
}
