use cargohold::{
    AdminConfig, Config, Endpoint, Localization, TypescriptConfig,
    js::{Js, Prop, When},
    sqlite,
};

use crate::apps::port_booking::{
    collections, endpoints::requests, env as app_env, globals::settings,
};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(collections::rooms())
        .collection(collections::bookings())
        .collection(collections::users())
        .collection(collections::comments())
        .collection(collections::photos())
        .db(sqlite(
            app_env::env()
                .prop("DATABASE_URL")
                .string()
                .unwrap_or_default(),
        ))
        .endpoint(Endpoint::post("/request", requests::post_request_handler))
        .endpoint(Endpoint::post("/stay", requests::post_stay_handler))
        .endpoint(Endpoint::post("/code", requests::post_code_handler))
        .endpoint(Endpoint::post("/menu", requests::post_menu_handler))
        .endpoint(Endpoint::get("/find", requests::get_find_handler))
        .global(settings::settings())
        .localization(Localization::new(vec!["de".into(), "en".into()], "de").fallback(true))
        .when_some(
            app_env::env().prop("PAYLOAD_SECRET").string(),
            |config, value| config.secret(value),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
