use cargohold::{
    Collection, Config, Endpoint, Global, Routes, TypescriptConfig, http::StatusCode, json,
    json_response, text,
};

use crate::apps::endpoints::endpoints::{collections, globals, root};

fn endpoints() -> Collection {
    Collection::new("endpoints")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .endpoint(Endpoint::get("/say-hello/joe-bloggs", |_| {
            json_response(StatusCode::OK, &json!({ "message": "Hey Joey!" }))
        }))
        .endpoint(Endpoint::get(
            "/say-hello/:group/:name",
            collections::get_say_hello_group_name_handler,
        ))
        .endpoint(Endpoint::get(
            "/say-hello/:name",
            collections::get_say_hello_name_handler,
        ))
        .endpoint(Endpoint::post("/whoami", collections::post_whoami_handler))
        .field(text("title"))
        .versions(false)
}

fn no_endpoints() -> Collection {
    Collection::new("no-endpoints")
        .endpoints(false)
        .field(text("name"))
        .graphql(false)
        .versions(false)
}

fn global_endpoints() -> Global {
    Global::new("global-endpoints")
        .endpoint(Endpoint::post("/global", globals::post_global_handler))
        .versions(false)
}

fn global_no_endpoints() -> Global {
    Global::new("global-no-endpoints")
        .endpoints(false)
        .field(text("name"))
        .graphql(false)
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .collection(endpoints())
        .collection(no_endpoints())
        .endpoint(Endpoint::get("/user", root::get_user_handler))
        .endpoint(
            Endpoint::get("/user/without-auth", root::get_user_without_auth_handler).without_auth(),
        )
        .endpoint(Endpoint::post("/path", root::post_path_handler))
        .endpoint(Endpoint::get("/path", |_| {
            json_response(StatusCode::OK, &json!({ "message": "Hello, world!" }))
        }))
        .endpoint(Endpoint::get("/path/i18n", root::get_path_i18n_handler))
        .endpoint(Endpoint::get("/root", |_| {
            json_response(StatusCode::OK, &json!({ "message": "Hello, world!" }))
        }))
        .endpoint(Endpoint::post("/root", root::post_root_handler))
        .endpoint(Endpoint::options(
            "/custom-cors",
            root::options_custom_cors_handler,
        ))
        .global(global_endpoints())
        .global(global_no_endpoints())
        .routes(Routes {
            api: "/custom-api".into(),
            ..Routes::default()
        })
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
