use cargohold::{Config, Endpoint, Error, Req, Response, Result, TypescriptConfig, document};

// Not ported yet: hmr/config.ts:22
//
// (req) =>
// Response.json({
//   afterHotReloadConfigMarker: req.payload.config.custom.afterHotReloadConfigMarker,
//   configMarker: req.payload.config.custom.configMarker,
// })
fn get_config_marker_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("hmr/config.ts:22"))
}

// Not ported yet: hooks.afterHotReload, hmr/config.ts:32
pub fn config(config: Config) -> Config {
    config
        .custom(document! { "configMarker": "initial" })
        .endpoint(Endpoint::get("/config-marker", get_config_marker_handler))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
