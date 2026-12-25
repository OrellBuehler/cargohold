use std::env;

use cargohold::{AdminConfig, Collection, Config, Endpoint, Error, Req, Response, Result};

use crate::apps::base_path::collections::posts;

fn media() -> Collection {
    Collection::new("media").upload(true).versions(false)
}

// Not ported yet: base-path/config.ts:25
//
// () => {
//   return new Response('Custom Endpoint Response')
// }
fn get_custom_endpoint_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("base-path/config.ts:25"))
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
            env::var("PORT").unwrap_or_else(|_| "3000".into())
        ))
}
