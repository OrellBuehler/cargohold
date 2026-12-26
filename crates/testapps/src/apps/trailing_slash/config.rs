use std::env;

use cargohold::{AdminConfig, Config, js::Js};

use crate::apps::trailing_slash::{collections::posts, seed};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(false))
        .collection(posts::posts())
        .on_init(seed::seed)
        .server_url(format!(
            "http://localhost:{}",
            env::var("PORT").ok().truthy_or("3000").to_text()
        ))
}
