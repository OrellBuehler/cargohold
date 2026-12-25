use std::env;

use cargohold::{AdminConfig, Config};

use crate::apps::trailing_slash::{collections::posts, seed};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(false))
        .collection(posts::posts())
        .on_init(seed::seed)
        .server_url(format!(
            "http://localhost:{}",
            env::var("PORT").unwrap_or_else(|_| "3000".into())
        ))
}
