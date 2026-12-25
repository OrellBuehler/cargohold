use cargohold::{
    AdminConfig, Config, Endpoint, Error, Req, Response, Result, TypescriptConfig, document,
};

use crate::apps::plugin_sentry::collections::{posts, users};

// Not ported yet: plugin-sentry/config.ts:29
//
// () => {
//   throw new APIError('Test Plugin-Sentry Exception', 500)
// }
fn get_exception_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("plugin-sentry/config.ts:29"))
}

// Not ported yet: plugins (sentryPlugin), plugin-sentry/config.ts:37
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
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
