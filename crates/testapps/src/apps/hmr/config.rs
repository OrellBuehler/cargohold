use cargohold::{
    Config, Document, Endpoint, Req, Response, Result, TypescriptConfig, document,
    http::StatusCode,
    js::{Assign, Prop, part_of},
    json_response,
};

fn get_config_marker_handler(req: Req) -> Result<Response> {
    json_response(
        StatusCode::OK,
        &Document::new()
            .with(
                "afterHotReloadConfigMarker",
                part_of(&req.cms.config.custom).prop("afterHotReloadConfigMarker"),
            )
            .with(
                "configMarker",
                part_of(&req.cms.config.custom).prop("configMarker"),
            ),
    )
}

// Not ported yet: hooks.afterHotReload, hmr/config.ts:32
pub fn config(config: Config) -> Config {
    config
        .custom(document! { "configMarker": "initial" })
        .endpoint(Endpoint::get("/config-marker", get_config_marker_handler))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
