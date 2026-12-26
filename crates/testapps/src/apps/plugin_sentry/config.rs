use cargohold::{
    AdminConfig, Config, Endpoint, Error, Req, Response, Result, TypescriptConfig, document,
    js::random_hex,
    plugins::sentry::{SentryOptions, sentry_plugin},
};

use crate::apps::plugin_sentry::collections::{posts, users};

fn get_exception_handler(_: Req) -> Result<Response> {
    Err(Error::internal("Test Plugin-Sentry Exception"))
}

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .components(document! { "beforeDashboard": ["/TestErrors.js#TestErrors"] })
                .user("users"),
        )
        .collection(posts::posts())
        .collection(users::users())
        .endpoint(Endpoint::get("/exception", get_exception_handler))
        .plugin(sentry_plugin(
            SentryOptions::new()
                .capture_errors([400, 403, 404])
                .capture_exception(|_| random_hex(16))
                .debug(true),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
