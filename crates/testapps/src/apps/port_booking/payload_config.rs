use cargohold::{
    AdminConfig, Config, Endpoint, Localization, Req, TypescriptConfig,
    js::{Js, Prop, When},
    sqlite,
};

use crate::apps::port_booking::{
    collections,
    endpoints::{guarded, requests},
    env as app_env,
    globals::settings,
    lib::guards,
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
        .endpoint(Endpoint::get(
            "/guarded/plain",
            guarded::get_guarded_plain_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/key",
            guarded::get_guarded_key_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/count",
            guarded::get_guarded_count_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/any",
            guarded::get_guarded_any_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/user",
            guarded::get_guarded_user_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/admin",
            guarded::get_guarded_admin_handler,
        ))
        .endpoint(Endpoint::post(
            "/guarded/title",
            guarded::post_guarded_title_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/rooms/:id",
            guarded::get_guarded_rooms_id_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/name",
            guarded::get_guarded_name_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/sizes",
            guarded::get_guarded_sizes_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/headers",
            guarded::get_guarded_headers_handler,
        ))
        .endpoint(Endpoint::get(
            "/guarded/redirect",
            guarded::get_guarded_redirect_handler,
        ))
        .endpoint(Endpoint::get("/guarded/chosen", |req: Req| {
            guards::chosen(&req)
        }))
        .endpoint(Endpoint::get(
            "/guarded/work",
            guarded::get_guarded_work_handler,
        ))
        .global(settings::settings())
        .localization(Localization::new(vec!["de".into(), "en".into()], "de").fallback(true))
        .when_some(
            app_env::env().prop("PAYLOAD_SECRET").string(),
            |config, value| config.secret(value),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
