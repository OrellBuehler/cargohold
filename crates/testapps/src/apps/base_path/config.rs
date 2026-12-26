use std::env;

use cargohold::{AdminConfig, Collection, Config, Endpoint, Req, Response, js::Js};

use crate::apps::base_path::collections::posts;

fn media() -> Collection {
    Collection::new("media").upload(true).versions(false)
}

fn get_custom_endpoint_handler(_: Req) -> Response {
    Response::new("Custom Endpoint Response".into())
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(false))
        .collection(posts::posts())
        .collection(media())
        .endpoint(Endpoint::get(
            "/custom-endpoint",
            get_custom_endpoint_handler,
        ))
        .server_url(format!(
            "http://localhost:{}",
            env::var("PORT").ok().truthy_or("3000").to_text()
        ))
}
