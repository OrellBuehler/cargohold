use cargohold::{Collection, Config, relationship, text};

fn users() -> Collection {
    Collection::new("users").authorship(false).auth(true)
}

fn text_id_posts() -> Collection {
    Collection::new("text-id-posts")
        .authorship(false)
        .field(text("id"))
        .field(relationship("author", "users"))
}

pub fn config(config: Config) -> Config {
    config.collection(users()).collection(text_id_posts())
}
